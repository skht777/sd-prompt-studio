import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { fireEvent } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SuggestRow } from "../../src/components/SuggestRow";
import type { SuggestHit } from "../../src/types/suggest";

const HITS: SuggestHit[] = [
  {
    name: "school uniform",
    ja: "学校制服",
    ja_source: "manual",
    post_count: 832265,
    pmi: 4.2,
    count: 800,
    matched: 2,
  },
  {
    name: "serafuku",
    ja: null,
    ja_source: null,
    post_count: 300000,
    pmi: 3.9,
    count: 150,
    matched: 1,
  },
  {
    name: "pleated skirt",
    ja: null,
    ja_source: null,
    post_count: 650000,
    pmi: 4.8,
    count: 700,
    matched: 1,
  },
  { name: "apron", ja: null, ja_source: null, post_count: 200000, pmi: 2.0, count: 90, matched: 1 },
];

function stubSuggestApi(hits: SuggestHit[] = HITS) {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/suggest")) {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(hits) });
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
        post_count: 60000,
        pmi: 3.0,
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
        post_count: 300000,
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

  it("入力タグが空ならフェッチせず行も出さない", () => {
    stubSuggestApi();
    renderRow({ inputTags: [] });
    expect(screen.queryByTestId("suggest-row-attire")).toBeNull();
    expect(vi.mocked(fetch)).not.toHaveBeenCalled();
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
