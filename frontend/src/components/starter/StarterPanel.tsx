import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { startersOptions } from "../../hooks/api/starters";
import { useCatalogStore } from "../../stores/catalogStore";
import { useSlotStore } from "../../stores/slotStore";
import { useUiStore } from "../../stores/uiStore";
import { STARTER_AXES } from "../../types/starters";
import type { Starter, StarterAxis } from "../../types/starters";
import type { SlotAxis } from "../../types/slots";
import { StarterCard } from "./StarterCard";
import { StarterUndoToast } from "./StarterUndoToast";
import { deriveStarterMode } from "./starterMode";

interface UndoState {
  label: string;
  added: { axis: SlotAxis; name: string }[];
}

// スタートパネル(starters spec §2)
// - 空ボード: 大パネル(種 3 枚 + 別の 3 案 + まっさら)
// - 非空ボード: 1 行の縮退バー(クリックで再展開)
// - 対象 6 軸がすべて埋まったら消える
export function StarterPanel() {
  const starters = useQuery(startersOptions());
  const slots = useSlotStore((s) => s.slots);
  const applyStarter = useSlotStore((s) => s.applyStarter);
  const removeTag = useSlotStore((s) => s.removeTag);
  const collapsed = useUiStore((s) => s.starterCollapsed);
  const expanded = useUiStore((s) => s.starterExpanded);
  const page = useUiStore((s) => s.starterPage);
  const setCollapsed = useUiStore((s) => s.setStarterCollapsed);
  const setExpanded = useUiStore((s) => s.setStarterExpanded);
  const nextPage = useUiStore((s) => s.nextStarterPage);
  const setImportOpen = useUiStore((s) => s.setImportOpen);
  const setRecipeListOpen = useUiStore((s) => s.setRecipeListOpen);
  const setExpressionDesignerOpen = useUiStore((s) => s.setExpressionDesignerOpen);
  const requestSearchFocus = useCatalogStore((s) => s.requestSearchFocus);
  const [undoState, setUndoState] = useState<UndoState | null>(null);

  const mode = deriveStarterMode(slots, collapsed, expanded);

  // 全タグ削除で空ボードに回帰したら手動畳みをリセットする(spec §2.3)
  const boardEmpty = Object.values(slots).every((tags) => tags.length === 0);
  const prevEmpty = useRef(boardEmpty);
  useEffect(() => {
    if (boardEmpty && !prevEmpty.current) {
      setCollapsed(false);
      setExpanded(false);
    }
    prevEmpty.current = boardEmpty;
  }, [boardEmpty, setCollapsed, setExpanded]);

  // 対象6軸が全て埋まって非表示(hidden)になっても、Undoトーストは適用直後の
  // 復元手段として独立に表示し続ける(spec §2.2: パネル/バーの表示条件と混同しない)
  const { data } = starters;
  const showBody = mode !== "hidden" && data !== undefined && data.length > 0;
  const totalPages = data === undefined ? 0 : Math.ceil(data.length / 3);
  const visible = data === undefined ? [] : data.slice(page * 3, page * 3 + 3);

  const apply = (starter: Starter) => {
    const names: Partial<Record<StarterAxis, string[]>> = {};
    for (const axis of STARTER_AXES) {
      const tags = starter.slots[axis];
      if (tags && tags.length > 0) {
        names[axis] = tags.map((t) => t.name);
      }
    }
    const added = applyStarter(names);
    // 適用で自動的に縮退へ戻す(手動展開フラグを下ろす)
    setExpanded(false);
    if (added.length > 0) {
      setUndoState({ label: starter.label, added });
    }
  };

  const undo = () => {
    if (undoState) {
      for (const { axis, name } of undoState.added) {
        removeTag(axis, name);
      }
      setUndoState(null);
    }
  };

  return (
    <>
      {showBody &&
        (mode === "bar" ? (
          <button
            type="button"
            data-testid="starter-bar"
            onClick={() => (boardEmpty ? setCollapsed(false) : setExpanded(true))}
            className="mx-4 mt-2 flex w-[calc(100%-2rem)] cursor-pointer items-center gap-2 rounded-lg border border-line bg-s1 px-3 py-1.5 text-xs text-muted hover:border-accent/40 hover:text-fg"
          >
            <span>🌱</span>
            <span>シーンの種 — 空いている軸(場所・時間・構図…)をまとめて埋める</span>
            <span className="ml-auto">▾</span>
          </button>
        ) : (
          <div
            data-testid="starter-panel"
            className="mx-4 mt-2 rounded-lg border border-line bg-s1 p-3"
          >
            <div className="text-sm text-fg">何を作るか決まっていなくても大丈夫。</div>
            <p className="mb-2 text-xs text-muted">
              シーンの種をひとつ選ぶと、場所・時間・構図などが入ります。あとから全部変えられます。
            </p>
            <div className="grid grid-cols-3 gap-2">
              {visible.map((starter) => (
                <StarterCard key={starter.id} starter={starter} onApply={apply} />
              ))}
            </div>
            <div className="mt-2 flex items-center gap-4 text-xs text-muted">
              <button
                type="button"
                onClick={() => nextPage(totalPages)}
                className="cursor-pointer hover:text-fg"
              >
                🎲 別の3案
              </button>
              <button
                type="button"
                onClick={() => (boardEmpty ? setCollapsed(true) : setExpanded(false))}
                className="cursor-pointer hover:text-fg"
              >
                — まっさらで始める
              </button>
              <span className="ml-auto flex gap-3">
                <button
                  type="button"
                  onClick={() => setExpressionDesignerOpen(true)}
                  className="cursor-pointer hover:text-fg"
                >
                  🎭 気分から
                </button>
                <button
                  type="button"
                  onClick={() => requestSearchFocus()}
                  className="cursor-pointer hover:text-fg"
                >
                  🔍 キャラから
                </button>
                <button
                  type="button"
                  onClick={() => setImportOpen(true)}
                  className="cursor-pointer hover:text-fg"
                >
                  ↥ 取り込む
                </button>
                <button
                  type="button"
                  onClick={() => setRecipeListOpen(true)}
                  className="cursor-pointer hover:text-fg"
                >
                  ◫ レシピ
                </button>
              </span>
            </div>
          </div>
        ))}
      {undoState !== null && (
        <StarterUndoToast
          label={undoState.label}
          count={undoState.added.length}
          onUndo={undo}
          onClose={() => setUndoState(null)}
        />
      )}
    </>
  );
}
