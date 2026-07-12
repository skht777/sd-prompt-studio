import type { SlotAxis } from "./slots";

// サジェスト行を出す軸 = バックエンド services/suggest.rs の受理語彙と同一集合
// (m4-design §2〜§3 SUGGEST_AXES。subject/rating はシードチップ、character/style は
// 共起側にデータが存在しないため対象外)
export const SUGGEST_AXES = [
  "appearance",
  "expression",
  "attire",
  "activity",
  "nsfw_act",
  "framing",
  "location",
  "time_weather",
  "other",
] as const satisfies readonly SlotAxis[];

export type SuggestAxis = (typeof SUGGEST_AXES)[number];

export function isSuggestAxis(axis: SlotAxis): axis is SuggestAxis {
  return (SUGGEST_AXES as readonly SlotAxis[]).includes(axis);
}

// suggest の入力タグを集める軸(subject + コンテンツ 9 軸。m4-design §2 —
// character / rating / style / negative / quality は送らない)
export const SUGGEST_INPUT_AXES = [
  "subject",
  ...SUGGEST_AXES,
] as const satisfies readonly SlotAxis[];

// GET /api/suggest のレスポンス要素(backend services/suggest.rs SuggestHit と対応)
export interface SuggestHit {
  name: string;
  ja: string | null;
  ja_source: "seed" | "manual" | "machine" | null;
  post_count: number;
  pmi: number;
  count: number;
  matched: number;
}
