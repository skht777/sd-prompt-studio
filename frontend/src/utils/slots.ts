import type { SlotAxis, SlotTag } from "../types/slots";

// 空スロットを落としたレシピ保存・エクスポート用 slots(compose payload と同じ空軸規則。
// SlotTag は素通し — 重みの正規化はストア側で済んでいる)
export function toRecipeSlots(
  slots: Record<SlotAxis, SlotTag[]>,
): Partial<Record<SlotAxis, SlotTag[]>> {
  return Object.fromEntries(Object.entries(slots).filter(([, tags]) => tags.length > 0));
}
