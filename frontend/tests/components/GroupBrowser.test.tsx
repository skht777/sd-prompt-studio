import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { GroupBrowser } from "../../src/components/GroupBrowser";
import { useCatalogStore } from "../../src/stores/catalogStore";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";
import type { TagHit } from "../../src/types/catalog";
import { routeTag } from "../../src/utils/slotRouting";

const originalOffsetWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
const originalOffsetHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetHeight");

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, value: 290 });
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", { configurable: true, value: 600 });
});

afterAll(() => {
  if (originalOffsetWidth) {
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", originalOffsetWidth);
  }
  if (originalOffsetHeight) {
    Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
  }
});

const TREE = [
  {
    slug: "attire-top",
    parent_slug: null,
    axis: "attire",
    label: "服装",
    tag_count: 0,
    children: [
      {
        slug: "attire-top--uniforms",
        parent_slug: "attire-top",
        axis: "attire",
        label: "制服",
        tag_count: 2,
        children: [],
      },
    ],
  },
];

const MEMBERS = [
  {
    name: "school uniform",
    ja: "学校制服",
    ja_source: "manual",
    axis: "attire",
    category: 0,
    post_count: 832_265,
    matched_via: "group",
  },
];

function stubFetch() {
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((input: RequestInfo | URL) => {
      const url = String(input);
      // メンバーは uniforms のみ返す(attire-top 直下は空 — 行の重複を避け DOM を一意に保つ)
      const body = url.includes("attire-top--uniforms/tags")
        ? MEMBERS
        : url.includes("/tags")
          ? []
          : TREE;
      return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
    }),
  );
}

function renderBrowser(onSelect: (hit: TagHit) => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <GroupBrowser onSelect={onSelect} />
    </QueryClientProvider>,
  );
}

describe("GroupBrowser", () => {
  beforeEach(() => {
    useCatalogStore.setState({
      query: "",
      axis: "attire",
      expandedGroups: [],
      scrollTarget: null,
    });
  });

  it("軸のグループをタグ数付きで表示する", async () => {
    stubFetch();
    renderBrowser();

    expect(await screen.findByText("服装")).toBeInTheDocument();
    // 折りたたみ中は子グループを描画しない
    expect(screen.queryByText("制服")).not.toBeInTheDocument();

    // 展開すると子グループ「制服」が tag_count バッジ込みの accessible name で出る(▸ は未展開のまま)。
    // ▸ラベル・件数バッジは別 span のため、accessible name の空白有無は環境依存 — \s* で吸収する
    fireEvent.click(await screen.findByRole("button", { name: /服装/u }));
    expect(await screen.findByRole("button", { name: /^▸\s*制服\s*2$/u })).toBeInTheDocument();
  });

  it("グループを展開するとメンバータグが出て投入できる", async () => {
    stubFetch();
    const onSelect = vi.fn();
    renderBrowser(onSelect);

    fireEvent.click(await screen.findByRole("button", { name: /服装/u }));
    fireEvent.click(await screen.findByRole("button", { name: /制服/u }));

    // 行テキストをクリック(親ボタンへバブル)。Task 18 で行に ⓘ が加わっても一意
    fireEvent.click(await screen.findByText("school uniform"));
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ name: "school uniform" }));
  });

  it("軸未選択なら軸見出し付きの全体マップになる", async () => {
    stubFetch();
    useCatalogStore.setState({ axis: null });
    renderBrowser();

    expect(await screen.findByText("服装", { selector: "h4" })).toBeInTheDocument();
  });

  it("同一タグが複数グループに属していてもキー重複なく両方表示する", async () => {
    // 本番カタログでは同一軸内の複数グループに属すタグが実在する(wince 等)。
    // 同時展開時に React の key が重複しないことを確認する。
    const SHARED_TREE = [
      {
        slug: "attire-top",
        parent_slug: null,
        axis: "attire",
        label: "服装",
        tag_count: 0,
        children: [
          {
            slug: "group-a",
            parent_slug: "attire-top",
            axis: "attire",
            label: "グループA",
            tag_count: 1,
            children: [],
          },
          {
            slug: "group-b",
            parent_slug: "attire-top",
            axis: "attire",
            label: "グループB",
            tag_count: 1,
            children: [],
          },
        ],
      },
    ];
    const SHARED_MEMBER = [
      {
        name: "wince",
        ja: "たじろぐ",
        ja_source: "manual",
        axis: "attire",
        category: 0,
        post_count: 100,
        matched_via: "group",
      },
    ];
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("group-a/tags") || url.includes("group-b/tags")) {
          return Promise.resolve({ ok: true, json: () => Promise.resolve(SHARED_MEMBER) });
        }
        if (url.includes("/tags")) {
          return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(SHARED_TREE) });
      }),
    );
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    useCatalogStore.setState({ expandedGroups: ["attire-top", "group-a", "group-b"] });
    renderBrowser();

    const rows = await screen.findAllByText("wince");
    expect(rows).toHaveLength(2);
    const hasKeyWarning = errorSpy.mock.calls.some((args) =>
      args.some((a) => typeof a === "string" && a.includes("same key")),
    );
    expect(hasKeyWarning).toBe(false);
    errorSpy.mockRestore();
  });

  it("scrollTargetが設定されると祖先を展開してスクロール予約を消化する", async () => {
    stubFetch();
    useCatalogStore.setState({
      query: "",
      axis: "attire",
      expandedGroups: [],
      scrollTarget: "attire-top--uniforms",
    });
    renderBrowser();

    // ツリー到着後のエフェクトで祖先(attire-top)→対象(attire-top--uniforms)の順に展開し、
    // 再実行でスクロール予約(scrollTarget)を消化して null に戻す
    await waitFor(() => {
      const s = useCatalogStore.getState();
      expect(s.expandedGroups).toEqual(
        expect.arrayContaining(["attire-top", "attire-top--uniforms"]),
      );
      expect(s.scrollTarget).toBeNull();
    });
  });

  it("現在ツリーに無い展開slugへはメンバー取得を発行しない", async () => {
    // 軸切替後、旧軸の展開記憶(stale-slug)が残っていても、
    // 現在のツリーに存在しない slug への /api/groups/{slug}/tags は発行しない
    stubFetch();
    useCatalogStore.setState({
      query: "",
      axis: "attire",
      expandedGroups: ["attire-top", "attire-top--uniforms", "stale-slug"],
      scrollTarget: null,
    });
    const fetchSpy = vi.mocked(fetch);
    renderBrowser();

    await screen.findByText("school uniform");
    expect(fetchSpy.mock.calls.some((call) => String(call[0]).includes("stale-slug/tags"))).toBe(
      false,
    );
  });

  it("メンバー取得に失敗すると取得失敗の文言を出す", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes("attire-top--uniforms/tags")) {
          return Promise.resolve({ ok: false, status: 500, json: () => Promise.resolve([]) });
        }
        if (url.includes("/tags")) {
          return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(TREE) });
      }),
    );
    useCatalogStore.setState({
      query: "",
      axis: "attire",
      expandedGroups: ["attire-top", "attire-top--uniforms"],
      scrollTarget: null,
    });
    renderBrowser();

    expect(await screen.findByText("取得に失敗しました")).toBeInTheDocument();
  });

  it("空状態文言は軸の有無で分岐する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve([]) }),
    );

    useCatalogStore.setState({ axis: "attire" });
    const { unmount } = renderBrowser();
    expect(await screen.findByText("この軸のグループはまだありません")).toBeInTheDocument();
    unmount();

    useCatalogStore.setState({ axis: null });
    renderBrowser();
    expect(await screen.findByText("グループがありません")).toBeInTheDocument();
  });

  describe("定番ピン留め", () => {
    const FRAMING_TREE = [
      {
        slug: "framing-composition",
        parent_slug: null,
        axis: "framing",
        label: "構図",
        tag_count: 0,
        children: [],
      },
    ];

    const FRAMING_DEFAULTS = [
      {
        axis: "framing",
        groups: [
          {
            label: "アングル",
            tags: [{ name: "from above", ja: "俯瞰", ja_source: "manual", post_count: 62_263 }],
          },
        ],
      },
    ];

    function stubFetchFraming(defaultsOk: boolean) {
      vi.stubGlobal(
        "fetch",
        vi.fn().mockImplementation((input: RequestInfo | URL) => {
          const url = String(input);
          if (url.includes("/api/defaults")) {
            return defaultsOk
              ? Promise.resolve({ ok: true, json: () => Promise.resolve(FRAMING_DEFAULTS) })
              : Promise.resolve({ ok: false, status: 500, json: () => Promise.resolve([]) });
          }
          if (url.includes("/tags")) {
            return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
          }
          return Promise.resolve({ ok: true, json: () => Promise.resolve(FRAMING_TREE) });
        }),
      );
    }

    beforeEach(() => {
      useCatalogStore.setState({
        query: "",
        axis: "framing",
        expandedGroups: [],
        scrollTarget: null,
      });
      useSlotStore.setState({ slots: emptySlots() });
    });

    it("軸の先頭に定番グループがピン留めされ、展開でタグが投入できる", async () => {
      stubFetchFraming(true);
      renderBrowser((hit) => useSlotStore.getState().addTag(routeTag(hit), hit.name));

      const pinned = await screen.findByText("定番");
      fireEvent.click(pinned);
      fireEvent.click(await screen.findByText("from above"));

      expect(useSlotStore.getState().slots.framing.map((t) => t.name)).toContain("from above");
    });

    it("defaultsの取得に失敗しても既存グループ表示は壊れない", async () => {
      stubFetchFraming(false);
      renderBrowser();

      expect(await screen.findByText(/構図/u)).toBeInTheDocument();
      expect(screen.queryByText("定番")).toBeNull();
    });
  });
});
