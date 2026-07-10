import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TagRow } from "../../src/components/TagRow";

const DETAIL = {
  name: "school uniform",
  ja: "学校制服",
  ja_source: "manual",
  axis: "attire",
  category: 0,
  post_count: 832_265,
  aliases: [],
  groups: [{ slug: "attire-top--uniforms", label: "制服", axis: "attire" }],
};

function renderRow(onSelect: () => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <TagRow
        name="school uniform"
        ja="学校制服"
        jaSource="manual"
        postCount={832_265}
        onSelect={onSelect}
      />
    </QueryClientProvider>,
  );
}

describe("TagRow", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(DETAIL) }),
    );
  });

  it("行の外側divをクリックするとonSelectが呼ばれる", () => {
    const onSelect = vi.fn();
    const { container } = renderRow(onSelect);

    const row = container.firstChild as HTMLElement;
    fireEvent.click(row);

    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("ⓘクリックではonSelectが呼ばれない", () => {
    const onSelect = vi.fn();
    renderRow(onSelect);

    fireEvent.click(screen.getByRole("button", { name: "school uniform の詳細" }));

    expect(onSelect).not.toHaveBeenCalled();
  });

  it("ポップオーバー内のボタンクリックでもonSelectが呼ばれない", async () => {
    const onSelect = vi.fn();
    renderRow(onSelect);

    fireEvent.click(screen.getByRole("button", { name: "school uniform の詳細" }));
    fireEvent.click(await screen.findByRole("button", { name: "制服" }));

    expect(onSelect).not.toHaveBeenCalled();
  });

  // 仮想化行はスクロール枠(overflow-y-auto)にクリップされるため、ポップオーバーは
  // 行のDOM外(body直下へPortal)に描画してクリップ・重なりを回避する
  it("詳細を開くとポップオーバーが行のDOM外(Portal)に描画される", () => {
    const { container } = renderRow();

    fireEvent.click(screen.getByRole("button", { name: "school uniform の詳細" }));

    const popover = screen.getByTestId("tag-info-popover");
    expect(container.contains(popover)).toBe(false);
    expect(popover.parentElement).toBe(document.body);
  });
});
