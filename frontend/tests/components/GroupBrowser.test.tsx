import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { GroupBrowser } from "../../src/components/GroupBrowser";
import { useCatalogStore } from "../../src/stores/catalogStore";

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

function renderBrowser(onSelect: (hit: unknown) => void = () => {}) {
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
});
