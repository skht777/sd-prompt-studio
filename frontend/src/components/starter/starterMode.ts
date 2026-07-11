import { STARTER_AXES } from "../../types/starters";
import type { SlotAxis, SlotTag } from "../../types/slots";

export type StarterMode = "panel" | "bar" | "hidden";

// スタートパネルの表示モードを導出する(starters spec §2.3)
// - 対象 6 軸がすべて埋まったら hidden(種の出番がない。手動フラグより優先)
// - 空ボード: 手動畳みなら bar、通常は panel
// - 非空ボード: 手動展開なら panel、通常は bar
export function deriveStarterMode(
  slots: Record<SlotAxis, SlotTag[]>,
  collapsed: boolean,
  expanded: boolean,
): StarterMode {
  if (STARTER_AXES.every((axis) => slots[axis].length > 0)) {
    return "hidden";
  }
  const boardEmpty = Object.values(slots).every((tags) => tags.length === 0);
  if (boardEmpty) {
    return collapsed ? "bar" : "panel";
  }
  return expanded ? "panel" : "bar";
}
