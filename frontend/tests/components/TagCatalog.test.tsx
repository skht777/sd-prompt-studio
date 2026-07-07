import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { TagCatalog } from "../../src/components/TagCatalog";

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

    fireEvent.click(await screen.findByRole("button", { name: /school uniform/u }));
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ name: "school uniform" }));
  });
});
