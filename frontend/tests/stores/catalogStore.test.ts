import { beforeEach, describe, expect, it } from "vitest";
import { useCatalogStore } from "../../src/stores/catalogStore";

describe("catalogStore", () => {
  beforeEach(() => {
    useCatalogStore.setState({
      query: "",
      axis: null,
      expandedGroups: [],
      scrollTarget: null,
      searchFocusRequested: false,
    });
  });

  it("toggleGroupで展開状態が反転する", () => {
    useCatalogStore.getState().toggleGroup("hair");
    expect(useCatalogStore.getState().expandedGroups).toEqual(["hair"]);
    useCatalogStore.getState().toggleGroup("hair");
    expect(useCatalogStore.getState().expandedGroups).toEqual([]);
  });

  it("expandGroupsは既存の展開を保ちつつ重複なく追加する", () => {
    useCatalogStore.setState({ expandedGroups: ["hair"] });
    useCatalogStore.getState().expandGroups(["hair", "hair--length"]);
    expect(useCatalogStore.getState().expandedGroups).toEqual(["hair", "hair--length"]);
  });

  it("openGroupは検索を抜けて軸を合わせ展開とスクロールを予約する", () => {
    useCatalogStore.setState({ query: "せいふく", axis: null });
    useCatalogStore.getState().openGroup("attire-top--uniforms", "attire");

    const s = useCatalogStore.getState();
    expect(s.query).toBe("");
    expect(s.axis).toBe("attire");
    expect(s.expandedGroups).toContain("attire-top--uniforms");
    expect(s.scrollTarget).toBe("attire-top--uniforms");
  });

  it("browseAxisは検索を消してその軸のブラウズにする", () => {
    useCatalogStore.setState({ query: "smile" });
    useCatalogStore.getState().browseAxis("appearance");
    expect(useCatalogStore.getState().query).toBe("");
    expect(useCatalogStore.getState().axis).toBe("appearance");
  });

  it("検索フォーカスを予約して消費できる", () => {
    useCatalogStore.getState().requestSearchFocus();
    expect(useCatalogStore.getState().searchFocusRequested).toBe(true);
    useCatalogStore.getState().clearSearchFocus();
    expect(useCatalogStore.getState().searchFocusRequested).toBe(false);
  });
});
