import { create } from "zustand";

// ペイン横断の UI 状態(モーダル/パネル開閉のみ。サーバー状態は持たない)
interface UiState {
  importOpen: boolean;
  recipeListOpen: boolean;
  expressionDesignerOpen: boolean;
  setImportOpen: (open: boolean) => void;
  setRecipeListOpen: (open: boolean) => void;
  setExpressionDesignerOpen: (open: boolean) => void;
}

export const useUiStore = create<UiState>((set) => ({
  importOpen: false,
  recipeListOpen: false,
  expressionDesignerOpen: false,
  setImportOpen: (importOpen) => set({ importOpen }),
  setRecipeListOpen: (recipeListOpen) => set({ recipeListOpen }),
  setExpressionDesignerOpen: (expressionDesignerOpen) => set({ expressionDesignerOpen }),
}));
