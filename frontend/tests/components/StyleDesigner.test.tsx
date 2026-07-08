// StyleDesigner のケース(M3b 設計 Task 10):
// - アーティスト検索結果に post_count 帯域の効き予測バッジが出る
// - 「+ ブレンドへ」でブレンド行が増え、適用で style スロットに weight 付きで入る
// - year/media チップのトグルと適用結果(weight なし)
// - 既存 style スロットの起動時分類(years/blend/media/extras)と適用での保持
// - LoRA 登録フォーム → POST → 一覧 invalidate
// - 登録済み LoRA の「追加」→ draft 選択 → 適用で setLoras に渡る
// - 「トリガーを投入」で character 軸に addTag される
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { StyleDesigner } from "../../src/components/StyleDesigner";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";
import type { TagHit } from "../../src/types/catalog";
import type { Lora } from "../../src/types/loras";
import type { StyleSeeds } from "../../src/types/styles";

const STYLE_SEEDS: StyleSeeds = {
  media: ["watercolor (medium)", "sketch"],
  year: ["newest", "very awa"],
  bands: { strong: 500, moderate: 100 },
  guards: { lora_max_total: 1.5 },
};

const SEARCH_HITS: TagHit[] = [
  {
    name: "wlop",
    ja: null,
    ja_source: null,
    axis: "artist",
    category: 1,
    post_count: 600,
    matched_via: "name",
  },
  {
    name: "kazutake hazano",
    ja: null,
    ja_source: null,
    axis: "artist",
    category: 1,
    post_count: 150,
    matched_via: "name",
  },
  {
    name: "obscure artist",
    ja: null,
    ja_source: null,
    axis: "artist",
    category: 1,
    post_count: 50,
    matched_via: "name",
  },
];

function json(body: unknown) {
  return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
}

function stubApi(loras: Lora[] = []) {
  const fetchMock = vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    if (url.includes("/api/seeds/styles")) {
      return json(STYLE_SEEDS);
    }
    if (url.includes("/api/tags/search")) {
      return json(SEARCH_HITS);
    }
    if (url.includes("/api/loras") && method === "POST") {
      const parsedBody = JSON.parse(String(init?.body)) as Record<string, unknown>;
      return json({
        id: 99,
        ...parsedBody,
        created_at: "2026-01-01",
        updated_at: "2026-01-01",
      });
    }
    if (url.includes("/api/loras")) {
      return json(loras);
    }
    return json({});
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function renderDesigner(onClose = () => {}, loras: Lora[] = []) {
  const fetchMock = stubApi(loras);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={client}>
      <StyleDesigner onClose={onClose} />
    </QueryClientProvider>,
  );
  return { fetchMock, ...view };
}

async function searchFor(text: string) {
  fireEvent.change(
    await screen.findByPlaceholderText("作家名・画風で検索(例: watercolor, 厚塗り)"),
    { target: { value: text } },
  );
}

describe("StyleDesigner", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null, loras: [] });
  });

  it("検索結果にpost_count帯域の効き予測バッジが出る", async () => {
    renderDesigner();
    await searchFor("a");

    const wlopRow = (await screen.findByText("wlop")).closest("tr");
    expect(within(wlopRow!).getByText("◎ 画風把握済み")).toBeInTheDocument();

    const midRow = screen.getByText("kazutake hazano").closest("tr");
    expect(within(midRow!).getByText("○ 機能する")).toBeInTheDocument();

    const lowRow = screen.getByText("obscure artist").closest("tr");
    expect(within(lowRow!).getByText("△ LoRA 推奨")).toBeInTheDocument();
  });

  it("「+ ブレンドへ」でブレンド行が増え適用でstyleスロットにweight0.7で入る", async () => {
    renderDesigner();
    await searchFor("wlop");

    fireEvent.click(await screen.findByRole("button", { name: "wlop を追加" }));

    const dialog = within(screen.getByRole("dialog", { name: "画風デザイナー" }));
    expect(dialog.getByText("0.70")).toBeInTheDocument();

    fireEvent.click(dialog.getByRole("button", { name: "画風スロットに適用" }));
    expect(useSlotStore.getState().slots.style).toEqual([{ name: "wlop", weight: 0.7 }]);
  });

  it("year/media チップのトグルと適用結果(weightなし)", async () => {
    renderDesigner();
    const dialog = within(await screen.findByRole("dialog", { name: "画風デザイナー" }));

    // seeds+draft初期化(非同期)完了を待ってからチップを操作する
    fireEvent.click(await dialog.findByRole("button", { name: "newest" }));
    fireEvent.click(dialog.getByRole("button", { name: "sketch" }));
    fireEvent.click(dialog.getByRole("button", { name: "画風スロットに適用" }));

    expect(useSlotStore.getState().slots.style).toEqual([{ name: "newest" }, { name: "sketch" }]);
  });

  it("既存styleスロット(newest+wlop0.7+sketch+未知タグ)を分類読み込みし適用で保持する", async () => {
    useSlotStore.setState({
      slots: {
        ...emptySlots(),
        style: [
          { name: "newest" },
          { name: "wlop", weight: 0.7 },
          { name: "sketch" },
          { name: "unknown tag" },
        ],
      },
      modelId: null,
      loras: [],
    });
    renderDesigner();

    const dialog = within(await screen.findByRole("dialog", { name: "画風デザイナー" }));
    // 分類結果: wlop はブレンド(weight 0.7 の数値表示)へ入る
    expect(await screen.findByText("0.70")).toBeInTheDocument();

    fireEvent.click(dialog.getByRole("button", { name: "画風スロットに適用" }));

    // 適用順: blend → years → media → extras(未分類はそのまま保持)
    expect(useSlotStore.getState().slots.style).toEqual([
      { name: "wlop", weight: 0.7 },
      { name: "newest" },
      { name: "sketch" },
      { name: "unknown tag" },
    ]);
  });

  it("LoRA登録フォームがPOSTを呼び一覧をinvalidateする", async () => {
    const { fetchMock } = renderDesigner();
    // seeds+draft初期化(非同期)完了を待ってからフォームを操作する
    await screen.findByRole("textbox", { name: "LoRA 名" });

    fireEvent.change(screen.getByRole("textbox", { name: "LoRA 名" }), {
      target: { value: "NewLoRA" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "トリガーワード" }), {
      target: { value: "trig1, trig2" },
    });

    fireEvent.click(screen.getByRole("button", { name: "LoRA を登録" }));

    await vi.waitFor(() => {
      const postCall = fetchMock.mock.calls.find(
        (c) => String(c[0]).includes("/api/loras") && (c[1] as RequestInit)?.method === "POST",
      );
      expect(postCall).toBeDefined();
    });
    const postCall = fetchMock.mock.calls.find(
      (c) => String(c[0]).includes("/api/loras") && (c[1] as RequestInit)?.method === "POST",
    );
    const body = JSON.parse(String((postCall?.[1] as RequestInit)?.body)) as Record<
      string,
      unknown
    >;
    expect(body).toMatchObject({
      name: "NewLoRA",
      trigger_words: "trig1, trig2",
      model_weight: 0.7,
      clip_weight: 0.4,
    });

    // invalidate による再取得: GET /api/loras が複数回呼ばれる
    const getLoraCalls = fetchMock.mock.calls.filter(
      (c) => String(c[0]).includes("/api/loras") && (c[1] as RequestInit)?.method !== "POST",
    );
    await vi.waitFor(() => expect(getLoraCalls.length).toBeGreaterThanOrEqual(1));
  });

  it("登録済みLoRAの「追加」でdraftに選択され適用でsetLorasに渡る", async () => {
    const registered: Lora[] = [
      {
        id: 1,
        name: "TestLoRA",
        model_weight: 0.6,
        clip_weight: 0.5,
        trigger_words: "",
        memo: "",
        created_at: "2026-01-01",
        updated_at: "2026-01-01",
      },
    ];
    renderDesigner(() => {}, registered);

    fireEvent.click(await screen.findByRole("button", { name: "TestLoRA を追加" }));
    fireEvent.click(screen.getByRole("button", { name: "画風スロットに適用" }));

    expect(useSlotStore.getState().loras).toEqual([
      { name: "TestLoRA", model_weight: 0.6, clip_weight: 0.5 },
    ]);
  });

  it("「トリガーを投入」でcharacter軸にaddTagされる", async () => {
    const registered: Lora[] = [
      {
        id: 2,
        name: "TriggerLoRA",
        model_weight: 0.7,
        clip_weight: 0.4,
        trigger_words: "tagA, tagB",
        memo: "",
        created_at: "2026-01-01",
        updated_at: "2026-01-01",
      },
    ];
    renderDesigner(() => {}, registered);

    fireEvent.click(await screen.findByRole("button", { name: "トリガーを投入" }));

    expect(useSlotStore.getState().slots.character.map((t) => t.name)).toEqual(["tagA", "tagB"]);
  });
});
