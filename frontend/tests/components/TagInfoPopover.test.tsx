import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { useRef } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TagInfoPopover } from "../../src/components/TagInfoPopover";
import { useCatalogStore } from "../../src/stores/catalogStore";

const DETAIL = {
  name: "school uniform",
  ja: "学校制服",
  ja_source: "manual",
  axis: "attire",
  category: 0,
  post_count: 832_265,
  aliases: ["seifuku"],
  groups: [{ slug: "attire-top--uniforms", label: "制服", axis: "attire" }],
};

// Portal 化に伴い anchorRef が必須。トリガー ⓘ を模したボタンと一緒にマウントする
function renderPopover(onClose: () => void = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  function Harness() {
    const anchorRef = useRef<HTMLButtonElement>(null);
    return (
      <>
        <button type="button" ref={anchorRef}>
          ⓘ
        </button>
        <TagInfoPopover name="school uniform" anchorRef={anchorRef} onClose={onClose} />
      </>
    );
  }
  return render(
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>,
  );
}

describe("TagInfoPopover", () => {
  beforeEach(() => {
    useCatalogStore.setState({
      query: "せいふく",
      axis: null,
      expandedGroups: [],
      scrollTarget: null,
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(DETAIL) }),
    );
  });

  it("日本語とpost数と軸バッジと所属グループチップを表示する", async () => {
    renderPopover();

    expect(await screen.findByText(/学校制服/u)).toBeInTheDocument();
    // 軸バッジ(spec §7.2)
    expect(screen.getByText("服装")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "制服" })).toBeInTheDocument();
  });

  // スクロール枠(overflow-y-auto)にクリップされないよう body 直下へ Portal + fixed 配置する
  it("body直下にPortalされposition:fixedで配置される", () => {
    renderPopover();

    const popover = screen.getByTestId("tag-info-popover");
    expect(popover.parentElement).toBe(document.body);
    expect(popover.style.position).toBe("fixed");
  });

  it("グループチップのクリックでブラウズへジャンプして閉じる", async () => {
    const onClose = vi.fn();
    renderPopover(onClose);

    fireEvent.click(await screen.findByRole("button", { name: "制服" }));

    const s = useCatalogStore.getState();
    expect(s.query).toBe("");
    expect(s.axis).toBe("attire");
    expect(s.scrollTarget).toBe("attire-top--uniforms");
    expect(onClose).toHaveBeenCalled();
  });

  it("タグ詳細の取得に失敗した場合は未収載メッセージを表示する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: false, status: 404, json: () => Promise.resolve({}) }),
    );
    renderPopover();

    expect(await screen.findByText("カタログに未収載のタグです")).toBeInTheDocument();
  });
});
