import type { TagHit } from "../types/catalog";
import type { SlotAxis } from "../types/slots";
import type { SlotSeeds } from "../types/presets";

// カタログの axis 値 → スロット軸(other_content のみ名称が異なる)
const CONTENT_AXES: Record<string, SlotAxis> = {
  appearance: "appearance",
  expression: "expression",
  attire: "attire",
  activity: "activity",
  nsfw_act: "nsfw_act",
  framing: "framing",
  location: "location",
  time_weather: "time_weather",
  other_content: "other",
};

// カタログのタグを投入先スロットへ振り分ける(M2 設計 §4)
// - 静的シード語彙(1girl / general 等)は subject/rating へ(チップ投入・decompose と同一規則)
// - category 4(キャラ)/3(作品) → character、1(アーティスト) → style
// - コンテンツ9軸 → 同名スロット、それ以外(軸未分類・meta 等) → other
export function routeTag(
  hit: Pick<TagHit, "axis" | "category"> & { name: string },
  seeds?: SlotSeeds,
): SlotAxis {
  if (seeds?.subject.includes(hit.name)) {
    return "subject";
  }
  if (seeds?.rating.includes(hit.name)) {
    return "rating";
  }
  if (hit.category === 4 || hit.category === 3) {
    return "character";
  }
  if (hit.category === 1) {
    return "style";
  }
  const routed = hit.axis === null ? undefined : CONTENT_AXES[hit.axis];
  return routed ?? "other";
}
