import { beforeEach, describe, expect, it } from "vitest";
import { useUiStore } from "../../src/stores/uiStore";

describe("uiStore", () => {
  beforeEach(() => {
    useUiStore.setState({
      importOpen: false,
      recipeListOpen: false,
      expressionDesignerOpen: false,
    });
  });

  it("各モーダルの開閉を独立に切り替えられる", () => {
    useUiStore.getState().setImportOpen(true);
    expect(useUiStore.getState().importOpen).toBe(true);
    expect(useUiStore.getState().recipeListOpen).toBe(false);
    useUiStore.getState().setImportOpen(false);
    expect(useUiStore.getState().importOpen).toBe(false);
  });

  it("別の3案は総ページ数で循環する", () => {
    useUiStore.setState({ starterPage: 0 });
    useUiStore.getState().nextStarterPage(3);
    expect(useUiStore.getState().starterPage).toBe(1);
    useUiStore.getState().nextStarterPage(3);
    useUiStore.getState().nextStarterPage(3);
    expect(useUiStore.getState().starterPage).toBe(0);
  });
});
