import { create } from "zustand";

// ペイン横断の UI 状態(モーダル/パネル開閉のみ。サーバー状態は持たない)
interface UiState {
  importOpen: boolean;
  recipeListOpen: boolean;
  expressionDesignerOpen: boolean;
  setImportOpen: (open: boolean) => void;
  setRecipeListOpen: (open: boolean) => void;
  setExpressionDesignerOpen: (open: boolean) => void;
  // スタートパネルの手動操作フラグ(セッション内のみ。localStorage 永続化しない — spec §2.3)
  starterCollapsed: boolean;
  starterExpanded: boolean;
  starterPage: number;
  setStarterCollapsed: (collapsed: boolean) => void;
  setStarterExpanded: (expanded: boolean) => void;
  nextStarterPage: (totalPages: number) => void;
}

export const useUiStore = create<UiState>((set) => ({
  importOpen: false,
  recipeListOpen: false,
  expressionDesignerOpen: false,
  setImportOpen: (importOpen) => set({ importOpen }),
  setRecipeListOpen: (recipeListOpen) => set({ recipeListOpen }),
  setExpressionDesignerOpen: (expressionDesignerOpen) => set({ expressionDesignerOpen }),
  starterCollapsed: false,
  starterExpanded: false,
  starterPage: 0,
  setStarterCollapsed: (starterCollapsed) => set({ starterCollapsed }),
  setStarterExpanded: (starterExpanded) => set({ starterExpanded }),
  // 「別の3案」: 定義順 3 件ずつ巡回し、一巡したら先頭へ戻る(spec §2.1)
  nextStarterPage: (totalPages) =>
    set((s) => ({ starterPage: totalPages > 0 ? (s.starterPage + 1) % totalPages : 0 })),
}));
