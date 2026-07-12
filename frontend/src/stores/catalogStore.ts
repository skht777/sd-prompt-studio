import { create } from "zustand";
import type { AxisFilter } from "../types/catalog";

interface CatalogState {
  query: string;
  axis: AxisFilter | null;
  expandedGroups: string[];
  scrollTarget: string | null;
  // 検索入力へのフォーカス予約(StarterPanel の「キャラから」が使う)
  searchFocusRequested: boolean;
  setQuery: (query: string) => void;
  setAxis: (axis: AxisFilter | null) => void;
  toggleGroup: (slug: string) => void;
  expandGroups: (slugs: string[]) => void;
  openGroup: (slug: string, axis: AxisFilter | null) => void;
  browseAxis: (axis: AxisFilter) => void;
  clearScrollTarget: () => void;
  requestSearchFocus: () => void;
  clearSearchFocus: () => void;
}

// カタログペインの UI 状態。モードは query が空かどうかから導出する(専用フラグを持たない)
export const useCatalogStore = create<CatalogState>((set) => ({
  query: "",
  axis: null,
  expandedGroups: [],
  scrollTarget: null,
  searchFocusRequested: false,
  setQuery: (query) => set({ query }),
  setAxis: (axis) => set({ axis }),
  toggleGroup: (slug) =>
    set((s) => ({
      expandedGroups: s.expandedGroups.includes(slug)
        ? s.expandedGroups.filter((g) => g !== slug)
        : [...s.expandedGroups, slug],
    })),
  expandGroups: (slugs) =>
    set((s) => ({ expandedGroups: [...new Set([...s.expandedGroups, ...slugs])] })),
  // 横歩き(§1.5): 検索モードを抜け、対象グループを展開してスクロールを予約する
  openGroup: (slug, axis) =>
    set((s) => ({
      query: "",
      axis,
      expandedGroups: s.expandedGroups.includes(slug)
        ? s.expandedGroups
        : [...s.expandedGroups, slug],
      scrollTarget: slug,
    })),
  // スロットヘッダの「探す」: その軸のブラウズモードを開く
  browseAxis: (axis) => set({ query: "", axis }),
  clearScrollTarget: () => set({ scrollTarget: null }),
  requestSearchFocus: () => set({ searchFocusRequested: true }),
  clearSearchFocus: () => set({ searchFocusRequested: false }),
}));
