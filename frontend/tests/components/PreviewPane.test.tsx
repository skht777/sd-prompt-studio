import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PreviewPane } from "../../src/components/PreviewPane";
import { toComposePayload } from "../../src/hooks/api/compose";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const COMPOSE_RESULT = {
  prompt: "smile, school uniform, masterpiece",
  negative: "lowres, extra fingers",
  tokens: {
    total: 6,
    per_tag: [
      { tag: "smile", axis: "expression", count: 1 },
      { tag: "school uniform", axis: "attire", count: 3 },
      { tag: "masterpiece", axis: "quality", count: 2 },
    ],
    chunks: [6],
  },
  negative_tokens: { total: 4, chunks: [4] },
  warnings: [],
  lora_suffix: "",
};

const EXPORT_RESULT = {
  files: { "prompt.txt": "smile, school uniform, masterpiece\n\nNegative prompt: lowres\n" },
  notes: [],
};

const MODEL_PRESETS_RESPONSE = [
  {
    id: "noobai-xl-vpred",
    arch: "noobai",
    name: "NoobAI XL (V-pred)",
    slot_order: [],
    quality_tags: "masterpiece",
    quality_position: "tail",
    negative_preset: "lowres",
    year_tags: [],
    gen_params: {
      cfg: "4-5",
      steps: "28-35",
      sampler: "Euler",
      notes: "V-pred: RescaleCFG(0.2)",
    },
    emphasis_policy: "conservative",
    tag_format: "danbooru",
  },
  {
    id: "illustrious-both",
    arch: "illustrious",
    name: "Illustrious (Both Quality)",
    slot_order: [],
    quality_tags: "masterpiece",
    quality_position: "both",
    negative_preset: "lowres",
    year_tags: [],
    gen_params: {
      cfg: "7-8",
      steps: "25-30",
      sampler: "DPM++ 2M",
      notes: "",
    },
    emphasis_policy: "liberal",
    tag_format: "danbooru",
  },
];

function jsonResponse(body: unknown) {
  return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
}

function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/compose")) {
        return jsonResponse(COMPOSE_RESULT);
      }
      if (url.includes("/api/presets/models")) {
        return jsonResponse(MODEL_PRESETS_RESPONSE);
      }
      if (url.includes("/api/export")) {
        return jsonResponse(EXPORT_RESULT);
      }
      return jsonResponse({});
    }),
  );
}

// compose だけ永久に pending のままにするスタブ(初回 fetch 未着の状態を再現)。
// モデル切替直後など「新結果が届くまでは古い結果を出さない/コピーさせない」ことの検証に使う
function stubApiPendingCompose() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/compose")) {
        return new Promise(() => {});
      }
      if (url.includes("/api/presets/models")) {
        return jsonResponse(MODEL_PRESETS_RESPONSE);
      }
      return jsonResponse({});
    }),
  );
}

function renderPane() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <PreviewPane />
    </QueryClientProvider>,
  );
}

describe("PreviewPane", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: "noobai-xl-vpred",
      dismissed: [],
      profile: "a1111",
      loras: [],
      recipeName: null,
    });
  });

  it("compose結果のトークン数と直列化文字列を表示する", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().addTag("attire", "school uniform");
    renderPane();

    expect(await screen.findByText("smile, school uniform, masterpiece")).toBeInTheDocument();
    expect(screen.getByTestId("token-total")).toHaveTextContent("6 / 75");
  });

  it("スロットが空のときはcompose APIを呼ばずプレースホルダを出す", () => {
    // 推奨生成パラメータ表示のためプリセット一覧は常時取得するが、
    // compose は空ペイロードでは呼ばれないことを確認する
    const fetchMock = vi.fn((_input: RequestInfo | URL) =>
      Promise.resolve({ ok: true, json: () => Promise.resolve([]) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    renderPane();

    expect(fetchMock.mock.calls.filter((c) => String(c[0]).includes("/api/compose"))).toHaveLength(
      0,
    );
    expect(
      screen.getByText("種やタグを選ぶと、ここでトークン数とモデル向け文法を自動確認します"),
    ).toBeInTheDocument();
    // 空ボードでは採点 UI(0/75 バー・コピーボタン等)自体を出さない
    expect(screen.queryByTestId("prompt-preview")).toBeNull();
    expect(screen.queryByRole("button", { name: "コピー" })).toBeNull();
  });

  it("コピーでクリップボードに直列化文字列を書き込む", async () => {
    stubApi();
    const writeText = vi.fn().mockResolvedValue(undefined);
    // jsdom に navigator.clipboard が無いためテスト内でのみ定義する
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform, masterpiece");

    fireEvent.click(screen.getByRole("button", { name: "コピー" }));

    expect(writeText).toHaveBeenCalledWith("smile, school uniform, masterpiece");
    expect(await screen.findByText("コピーしました")).toBeInTheDocument();
  });

  it("タグを全削除するとプレースホルダ表示に戻る", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().addTag("attire", "school uniform");
    renderPane();

    expect(await screen.findByText("smile, school uniform, masterpiece")).toBeInTheDocument();

    act(() => {
      useSlotStore.getState().removeTag("expression", "smile");
      useSlotStore.getState().removeTag("attire", "school uniform");
    });

    expect(
      await screen.findByText("種やタグを選ぶと、ここでトークン数とモデル向け文法を自動確認します"),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "コピー" })).toBeNull();
  });

  it("クリップボード書き込み失敗時にフィードバックを出す", async () => {
    stubApi();
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    // jsdom に navigator.clipboard が無いためテスト内でのみ定義する
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform, masterpiece");

    fireEvent.click(screen.getByRole("button", { name: "コピー" }));

    expect(await screen.findByText("コピーできませんでした")).toBeInTheDocument();
  });

  it("ネガティブ欄とそのトークン数を表示しコピーできる", async () => {
    stubApi();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    expect(await screen.findByText("lowres, extra fingers")).toBeInTheDocument();
    expect(screen.getByTestId("negative-total")).toHaveTextContent("4 / 75");
    fireEvent.click(screen.getByRole("button", { name: "ネガティブをコピー" }));
    expect(writeText).toHaveBeenCalledWith("lowres, extra fingers");
  });

  it("推奨生成パラメータを表示する", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(await screen.findByText("CFG 4-5")).toBeInTheDocument();
    expect(screen.getByText(/RescaleCFG/u)).toBeInTheDocument();
  });

  it("モデル未選択のときはcompose APIを呼ばない", () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.setState({ modelId: null });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(fetchMock.mock.calls.filter((c) => String(c[0]).includes("/api/compose"))).toHaveLength(
      0,
    );
  });

  it("compose結果が届くまで「更新中」を表示しコピーを無効にする", async () => {
    // モデル切替直後などは placeholderData で旧結果が残るため、
    // isFetching/isPlaceholderData 中は新結果が届くまでコピー不能を維持する必要がある
    stubApiPendingCompose();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    expect(await screen.findByText("更新中…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "コピー" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "ネガティブをコピー" })).toBeDisabled();
  });

  it("compose結果のwarningsを警告リストに表示する", async () => {
    const withWarnings = {
      ...COMPOSE_RESULT,
      warnings: [
        {
          rule: "conflict",
          severity: "warning",
          message: "「day」と「night」は矛盾する可能性があります",
          targets: [
            { axis: "time_weather", tag: "day" },
            { axis: "time_weather", tag: "night" },
          ],
        },
      ],
    };
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("/api/compose")) {
          return jsonResponse(withWarnings);
        }
        return jsonResponse([]);
      }),
    );
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    expect(await screen.findByTestId("warning-list")).toHaveTextContent("矛盾する可能性");
  });

  it("compose結果のper_tagでバジェットバーのセグメントを描画する", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().addTag("attire", "school uniform");
    renderPane();

    await screen.findByText("smile, school uniform, masterpiece");
    const bar = screen.getByTestId("budget-bar");
    expect(bar.querySelector(".flex")?.children).toHaveLength(3);
  });

  it("quality_position=bothの場合、品質タグが2回並んでもセグメントが正確に描画される", async () => {
    // quality_position=both では backend の ordered_entries で品質タグが前後 2 回現れる。
    // key の重複がないこと(累積オフセット方式で一意化)を検証する
    const composeResultBoth = {
      prompt: "smile, school uniform, masterpiece, masterpiece",
      negative: "lowres, extra fingers",
      tokens: {
        total: 8,
        per_tag: [
          { tag: "smile", axis: "expression", count: 1 },
          { tag: "masterpiece", axis: "quality", count: 2 },
          { tag: "school uniform", axis: "attire", count: 3 },
          { tag: "masterpiece", axis: "quality", count: 2 },
        ],
        chunks: [8],
      },
      negative_tokens: { total: 4, chunks: [4] },
      warnings: [],
      lora_suffix: "",
    };

    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("/api/compose")) {
          return jsonResponse(composeResultBoth);
        }
        if (url.includes("/api/presets/models")) {
          return jsonResponse(MODEL_PRESETS_RESPONSE);
        }
        return jsonResponse({});
      }),
    );

    useSlotStore.setState({ modelId: "illustrious-both" });
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().addTag("attire", "school uniform");
    renderPane();

    await screen.findByText("smile, school uniform, masterpiece, masterpiece");
    const bar = screen.getByTestId("budget-bar");
    // per_tag が 4 要素なので、セグメント div も 4 つ存在すること
    expect(bar.querySelector(".flex")?.children).toHaveLength(4);
  });

  it("lora_suffixがあるときLoRA行を表示しLoRA込みでコピーする", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("/api/compose")) {
          return jsonResponse({ ...COMPOSE_RESULT, lora_suffix: "<lora:foo:0.8>" });
        }
        if (url.includes("/api/presets/models")) {
          return jsonResponse(MODEL_PRESETS_RESPONSE);
        }
        return jsonResponse({});
      }),
    );
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    expect(await screen.findByTestId("lora-suffix")).toHaveTextContent("<lora:foo:0.8>");

    fireEvent.click(screen.getByRole("button", { name: "LoRA 込みでコピー" }));

    expect(writeText).toHaveBeenCalledWith("smile, school uniform, masterpiece <lora:foo:0.8>");
  });

  it("lora_suffixが空文字ならLoRA節を表示しない", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    await screen.findByText("smile, school uniform, masterpiece");
    expect(screen.queryByTestId("lora-suffix")).toBeNull();
  });

  it("isStale中は前回結果にwarningsがあっても警告リストを表示しない", async () => {
    // compose が pending のまま戻らない状況(モデル切替直後など)を再現しつつ、
    // 直前に warnings 付き結果がキャッシュされていても isStale 中は出さないことを確認する回帰テスト
    stubApiPendingCompose();
    useSlotStore.getState().addTag("expression", "smile");
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const payload = toComposePayload(useSlotStore.getState().slots);
    client.setQueryData(["compose", "noobai-xl-vpred", "a1111", payload, []], {
      ...COMPOSE_RESULT,
      warnings: [
        {
          rule: "conflict",
          severity: "warning",
          message: "「day」と「night」は矛盾する可能性があります",
          targets: [
            { axis: "time_weather", tag: "day" },
            { axis: "time_weather", tag: "night" },
          ],
        },
      ],
    });
    render(
      <QueryClientProvider client={client}>
        <PreviewPane />
      </QueryClientProvider>,
    );

    expect(await screen.findByText("更新中…")).toBeInTheDocument();
    expect(screen.queryByTestId("warning-list")).toBeNull();
  });

  it("エクスポートで形式を選ぶとAPIを呼び結果モーダルを開く", async () => {
    stubApi();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform, masterpiece");

    fireEvent.click(screen.getByRole("button", { name: "エクスポート ▾" }));
    fireEvent.click(screen.getByRole("button", { name: "テキスト (.txt)" }));

    expect(await screen.findByRole("dialog", { name: "エクスポート結果" })).toBeInTheDocument();
    expect(screen.getByText("prompt.txt")).toBeInTheDocument();

    const fetchMock = vi.mocked(fetch);
    const exportCall = fetchMock.mock.calls.find((c) => String(c[0]).includes("/api/export"));
    expect(exportCall).toBeDefined();
    const body = JSON.parse(String(exportCall?.[1]?.body)) as {
      format: string;
      slots: Record<string, unknown>;
      exported_at?: string;
      name?: string;
    };
    expect(body.format).toBe("text");
    expect(body.slots.expression).toBeDefined();
    // exported_at はフロント付与の ISO 8601
    expect(body.exported_at).toMatch(/^\d{4}-\d{2}-\d{2}T/u);
    // 未保存ボード(recipeName null)では name キーを送らない
    expect(body.name).toBeUndefined();
  });

  it("保存済みレシピ名があればnameとして送る", async () => {
    stubApi();
    useSlotStore.setState({ recipeName: "マイレシピ" });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform, masterpiece");

    fireEvent.click(screen.getByRole("button", { name: "エクスポート ▾" }));
    fireEvent.click(screen.getByRole("button", { name: "レシピ JSON" }));
    await screen.findByRole("dialog", { name: "エクスポート結果" });

    const fetchMock = vi.mocked(fetch);
    const exportCall = fetchMock.mock.calls.find((c) => String(c[0]).includes("/api/export"));
    const body = JSON.parse(String(exportCall?.[1]?.body)) as { name?: string; format: string };
    expect(body.name).toBe("マイレシピ");
    expect(body.format).toBe("json");
  });

  it("isStale中はエクスポートボタンを無効化する", async () => {
    stubApiPendingCompose();
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();

    expect(await screen.findByText("更新中…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "エクスポート ▾" })).toBeDisabled();
  });

  it("presets未ロードでもエクスポート導線は描画される", async () => {
    // presets が空配列(preset === undefined)でも gen_params ブロックの外にあるため導線は出る
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("/api/compose")) {
          return jsonResponse(COMPOSE_RESULT);
        }
        return jsonResponse([]);
      }),
    );
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform, masterpiece");
    expect(screen.getByRole("button", { name: "エクスポート ▾" })).toBeInTheDocument();
  });
});
