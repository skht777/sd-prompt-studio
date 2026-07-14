import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SuggestRow } from "../../src/components/SuggestRow";
import type { AxisDefaults, DefaultTag } from "../../src/types/defaults";
import type { SuggestHit } from "../../src/types/suggest";

const HITS: SuggestHit[] = [
  {
    name: "school uniform",
    ja: "学校制服",
    ja_source: "manual",
    post_count: 832_265,
    pmi: 4.2,
    count: 800,
    matched: 2,
  },
  {
    name: "serafuku",
    ja: null,
    ja_source: null,
    post_count: 300_000,
    pmi: 3.9,
    count: 150,
    matched: 1,
  },
  {
    name: "pleated skirt",
    ja: null,
    ja_source: null,
    post_count: 650_000,
    pmi: 4.8,
    count: 700,
    matched: 1,
  },
  { name: "apron", ja: null, ja_source: null, post_count: 200_000, pmi: 2, count: 90, matched: 1 },
];

function defaultTag(name: string): DefaultTag {
  return { name, ja: null, ja_source: null, post_count: null };
}

// framing 軸の定番縮退テスト用フィクスチャ(1グループ6件。うち from side をボード搭載済み想定に使う)
const FRAMING_DEFAULTS: AxisDefaults[] = [
  {
    axis: "framing",
    groups: [
      {
        label: "アングル",
        tags: [
          "from below",
          "from above",
          "from behind",
          "from side",
          "straight-on",
          "dutch angle",
        ].map(defaultTag),
      },
    ],
  },
];

function stubSuggestApi(hits: SuggestHit[] = HITS, defaults: AxisDefaults[] = []) {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/suggest")) {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(hits) });
      }
      if (url.includes("/api/defaults")) {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(defaults) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
    }),
  );
}

// 共起 API を失敗させつつ /api/defaults のみ差し替えるスタブ(定番縮退のエラー経路用)
function stubFailingSuggestApi(defaults: AxisDefaults[]) {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/suggest")) {
        return Promise.resolve({ ok: false, json: () => Promise.resolve([]) });
      }
      if (url.includes("/api/defaults")) {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(defaults) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
    }),
  );
}

function renderRow(props?: Partial<Parameters<typeof SuggestRow>[0]>) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onAdd = vi.fn();
  render(
    <QueryClientProvider client={client}>
      <SuggestRow
        axis="attire"
        inputTags={["1girl", "classroom"]}
        boardTags={new Set()}
        expanded={false}
        onAdd={onAdd}
        {...props}
      />
    </QueryClientProvider>,
  );
  return onAdd;
}

describe("SuggestRow", () => {
  beforeEach(() => vi.unstubAllGlobals());

  it("候補を点線チップで上位3件表示しPMIを添える", async () => {
    stubSuggestApi();
    renderRow();
    expect(await screen.findByTestId("suggest-row-attire")).toBeInTheDocument();
    // API 順のまま先頭 3 件(4 件目 apron は出ない)
    expect(screen.getByText(/school uniform/u)).toBeInTheDocument();
    expect(screen.getByText(/PMI 4.2/u)).toBeInTheDocument();
    expect(screen.queryByText(/apron/u)).toBeNull();
  });

  it("展開時は10件まで表示する", async () => {
    stubSuggestApi();
    renderRow({ expanded: true });
    expect(await screen.findByText(/apron/u)).toBeInTheDocument();
  });

  it("ボード上の既存タグは除外する", async () => {
    stubSuggestApi();
    renderRow({ boardTags: new Set(["school uniform"]) });
    expect(await screen.findByTestId("suggest-row-attire")).toBeInTheDocument();
    expect(screen.queryByText(/school uniform/u)).toBeNull();
  });

  it("チップのクリックでonAddが呼ばれる", async () => {
    stubSuggestApi();
    const onAdd = renderRow();
    fireEvent.click(
      await screen.findByRole("button", { name: "school uniform をサジェストから追加" }),
    );
    expect(onAdd).toHaveBeenCalledWith("attire", "school uniform");
  });

  it("連動一致はPMIの代わりに連動ラベルをreason付きで出す", async () => {
    stubSuggestApi([
      {
        name: "smiling eyes",
        ja: null,
        ja_source: null,
        post_count: 60_000,
        pmi: 3,
        count: 100,
        matched: 1,
      },
    ]);
    renderRow({
      axis: "expression",
      links: [{ trigger: "smile", tags: ["smiling eyes"], reason: "目も笑わせる" }],
      expressionTags: ["smile"],
    });
    expect(await screen.findByText("連動")).toBeInTheDocument();
    expect(screen.queryByText(/PMI 3.0/u)).toBeNull();
    expect(screen.getByRole("button", { name: "smiling eyes をサジェストから追加" }).title).toBe(
      "目も笑わせる",
    );
  });

  it("機械翻訳のjaはtitleでも機プレフィックスを付ける", async () => {
    stubSuggestApi([
      {
        name: "serafuku",
        ja: "セーラー服",
        ja_source: "machine",
        post_count: 300_000,
        pmi: 3.9,
        count: 150,
        matched: 1,
      },
    ]);
    renderRow();
    const chip = await screen.findByRole("button", { name: "serafuku をサジェストから追加" });
    expect(chip.title).toBe("機: セーラー服");
  });

  it("候補ゼロなら行ごと出さない", async () => {
    stubSuggestApi([]);
    renderRow();
    await waitFor(() => {
      expect(screen.queryByTestId("suggest-row-attire")).toBeNull();
    });
  });

  it("入力タグが空でも /api/suggest へはフェッチしない(定番の該当がない軸では行も出ない)", () => {
    // attire 軸は定番フィクスチャに含まれない(defaults 既定 [])ため、
    // ボード空でも定番未該当(状態4)で行自体は出ない
    stubSuggestApi();
    renderRow({ inputTags: [] });
    expect(screen.queryByTestId("suggest-row-attire")).toBeNull();
    const suggestCalls = vi
      .mocked(fetch)
      .mock.calls.filter(([input]) => String(input).includes("/api/suggest"));
    expect(suggestCalls).toHaveLength(0);
  });

  it("ボードが空のとき定番チップを縮退表示し、クリックで投入できる", async () => {
    // /api/defaults → framing の定番6件(うち1件 from side はボード搭載済み)
    stubSuggestApi(HITS, FRAMING_DEFAULTS);
    const onAdd = vi.fn();
    renderRow({
      axis: "framing",
      inputTags: [],
      boardTags: new Set(["from side"]),
      onAdd,
    });
    const chips = await screen.findAllByRole("button");
    expect(chips.length).toBeLessThanOrEqual(5);
    // 搭載済みは出さない
    expect(screen.queryByText(/from side/u)).toBeNull();
    // 定番バッジ付き
    expect(screen.getAllByText("定番").length).toBe(chips.length);
    fireEvent.click(chips[0]);
    expect(onAdd).toHaveBeenCalledWith("framing", expect.any(String));
  });

  it("共起候補があるときは定番ではなく共起サジェストを出す", async () => {
    stubSuggestApi(
      [
        {
          name: "smile",
          ja: null,
          ja_source: null,
          post_count: 100_000,
          pmi: 3.5,
          count: 200,
          matched: 1,
        },
      ],
      FRAMING_DEFAULTS,
    );
    renderRow({ inputTags: ["1girl"], boardTags: new Set(["1girl"]), onAdd: vi.fn() });
    // PMI チップ
    expect(await screen.findByText(/smile/u)).toBeInTheDocument();
    // 定番バッジは出ない
    expect(screen.queryByText("定番")).toBeNull();
  });

  it("共起クエリがロード中の間は定番も含めて何も出さない(ちらつき防止)", () => {
    stubSuggestApi(HITS, FRAMING_DEFAULTS);
    renderRow({ axis: "framing", inputTags: ["1girl"], boardTags: new Set() });
    // フェッチ未解決の直後(isPending && fetchStatus !== "idle")は行ごと出ない
    expect(screen.queryByTestId("suggest-row-framing")).toBeNull();
  });

  it("共起クエリがエラーのときも定番チップへ縮退する", async () => {
    stubFailingSuggestApi(FRAMING_DEFAULTS);
    renderRow({ axis: "framing", inputTags: ["1girl"], boardTags: new Set() });
    expect((await screen.findAllByText("定番")).length).toBeGreaterThan(0);
  });

  it("表示後に入力タグが空になると行が消える(placeholderData 残留対策)", async () => {
    stubSuggestApi();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const props = {
      axis: "attire" as const,
      boardTags: new Set<string>(),
      expanded: false,
      onAdd: vi.fn(),
    };
    const { rerender } = render(
      <QueryClientProvider client={client}>
        <SuggestRow {...props} inputTags={["1girl"]} />
      </QueryClientProvider>,
    );
    expect(await screen.findByTestId("suggest-row-attire")).toBeInTheDocument();

    rerender(
      <QueryClientProvider client={client}>
        <SuggestRow {...props} inputTags={[]} />
      </QueryClientProvider>,
    );
    expect(screen.queryByTestId("suggest-row-attire")).toBeNull();
  });
});
