import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TagCatalog } from "../../src/components/TagCatalog";
import { useCatalogStore } from "../../src/stores/catalogStore";

// jsdom はレイアウト計算をしないため offsetWidth/offsetHeight が常に 0 になり、
// react-virtual が実測 0 で scrollRect を上書きして仮想行が描画されない。
// このファイル内に限定して固定サイズをスタブする(グローバル setup には置かない)。
const originalOffsetWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
const originalOffsetHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetHeight");

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
    configurable: true,
    value: 290,
  });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
    configurable: true,
    value: 600,
  });
});

afterAll(() => {
  if (originalOffsetWidth) {
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", originalOffsetWidth);
  }
  if (originalOffsetHeight) {
    Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
  }
});

function renderCatalog(onSelect: (hit: unknown) => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <TagCatalog onSelect={onSelect} />
    </QueryClientProvider>,
  );
}

const HITS = [
  {
    name: "school uniform",
    ja: "学校制服",
    ja_source: "manual",
    axis: "attire",
    category: 0,
    post_count: 832_265,
    matched_via: "alias",
  },
  {
    name: "serafuku",
    ja: "セーラー服",
    ja_source: "machine",
    axis: "attire",
    category: 0,
    post_count: 300_000,
    matched_via: "ja",
  },
];

describe("TagCatalog", () => {
  beforeEach(() => {
    useCatalogStore.setState({
      query: "",
      axis: null,
      expandedGroups: [],
      scrollTarget: null,
    });
  });

  it("クエリが空なら軸チップだけでグループブラウズが出る", async () => {
    const fetchMock = vi.fn().mockImplementation((input: RequestInfo | URL) =>
      Promise.resolve({
        ok: true,
        json: () =>
          Promise.resolve(
            String(input).includes("/api/groups")
              ? [
                  {
                    slug: "attire-top",
                    parent_slug: null,
                    axis: "attire",
                    label: "服装グループ",
                    tag_count: 0,
                    children: [],
                  },
                ]
              : [],
          ),
      }),
    );
    vi.stubGlobal("fetch", fetchMock);
    renderCatalog();

    fireEvent.click(screen.getByRole("button", { name: "服装" }));

    expect(await screen.findByText("服装グループ")).toBeInTheDocument();
    expect(String(fetchMock.mock.calls.at(-1)?.[0])).toContain("/api/groups?axis=attire");
  });

  it("クエリを入れると検索モードへ、消すとブラウズへ戻る", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) =>
        Promise.resolve({
          ok: true,
          json: () => Promise.resolve(String(input).includes("/api/groups") ? [] : HITS),
        }),
      ),
    );
    renderCatalog();

    const input = screen.getByPlaceholderText("タグを検索(日本語可)");
    fireEvent.change(input, { target: { value: "せいふく" } });
    expect(await screen.findByText("school uniform")).toBeInTheDocument();

    fireEvent.change(input, { target: { value: "" } });
    // axis 未選択(null)のままなので、Fix 5 の分岐で軸非選択用の文言になる
    expect(await screen.findByText("グループがありません")).toBeInTheDocument();
  });

  it("openGroupすると即座にブラウズモードへ切り替わる", async () => {
    const fetchMock = vi.fn().mockImplementation((input: RequestInfo | URL) =>
      Promise.resolve({
        ok: true,
        json: () => Promise.resolve(String(input).includes("/api/groups") ? [] : HITS),
      }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useCatalogStore.setState({ query: "せいふく", axis: null });
    renderCatalog();

    expect(await screen.findByText("school uniform")).toBeInTheDocument();
    fetchMock.mockClear();

    // openGroup は query を同期的に空にする。debouncedQuery の300ms待ちなしに
    // GroupBrowser 側の groups フェッチが即座に発行される
    // (=isBrowseが生queryから即時導出される。debouncedQuery基準だと300ms は旧クエリのままで発火しない)
    act(() => {
      useCatalogStore.getState().openGroup("attire-top--uniforms", "attire");
    });

    expect(
      fetchMock.mock.calls.some((call) => String(call[0]).includes("/api/groups?axis=attire")),
    ).toBe(true);
  });

  it("検索結果を日本語ラベルとpost数付きで表示し機械翻訳にバッジを付ける", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(HITS) }),
    );
    renderCatalog();

    fireEvent.change(screen.getByPlaceholderText("タグを検索(日本語可)"), {
      target: { value: "せいふく" },
    });

    expect(await screen.findByText("school uniform")).toBeInTheDocument();
    expect(screen.getByText("832.3K")).toBeInTheDocument();
    // 機械翻訳バッジは machine の行にのみ付く
    expect(screen.getAllByText("機")).toHaveLength(1);
  });

  it("軸チップをクリックするとaxisパラメータ付きで検索する", async () => {
    const fetchMock = vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(HITS) });
    vi.stubGlobal("fetch", fetchMock);
    renderCatalog();

    fireEvent.click(screen.getByRole("button", { name: "服装" }));
    fireEvent.change(screen.getByPlaceholderText("タグを検索(日本語可)"), {
      target: { value: "seifuku" },
    });

    await screen.findByText("school uniform");
    expect(String(fetchMock.mock.calls.at(-1)?.[0])).toContain("axis=attire");
  });

  it("行クリックでonSelectにヒットが渡る", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(HITS) }),
    );
    const onSelect = vi.fn();
    renderCatalog(onSelect);

    fireEvent.change(screen.getByPlaceholderText("タグを検索(日本語可)"), {
      target: { value: "せいふく" },
    });

    fireEvent.click(await screen.findByText("school uniform"));
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ name: "school uniform" }));
  });
});
