// カタログ検索の型(backend routers/tags.rs のレスポンスと対応)

export const AXIS_FILTERS = [
  "appearance",
  "expression",
  "attire",
  "activity",
  "nsfw_act",
  "framing",
  "location",
  "time_weather",
  "other",
  "character",
  "artist",
] as const;

export type AxisFilter = (typeof AXIS_FILTERS)[number];

export const AXIS_LABELS: Record<AxisFilter, string> = {
  appearance: "容姿",
  expression: "表情",
  attire: "服装",
  activity: "行為",
  nsfw_act: "NSFW",
  framing: "構図",
  location: "場所",
  time_weather: "時間",
  other: "その他",
  character: "キャラ",
  artist: "画風",
};

export interface TagHit {
  name: string;
  ja: string | null;
  ja_source: "seed" | "manual" | "machine" | null;
  axis: string | null;
  category: number;
  post_count: number;
  matched_via: "name" | "ja" | "alias" | "group";
}

// タググループ(backend routers/groups.rs のレスポンスと対応)
export interface TagGroupNode {
  slug: string;
  parent_slug: string | null;
  axis: string;
  label: string;
  tag_count: number;
  children: TagGroupNode[];
}

export interface TagGroupRef {
  slug: string;
  label: string;
  axis: string;
}

// GET /api/tags/{name} のレスポンス
export interface TagDetail {
  name: string;
  ja: string | null;
  ja_source: "seed" | "manual" | "machine" | null;
  axis: string | null;
  category: number;
  post_count: number;
  aliases: string[];
  groups: TagGroupRef[];
}

// catalog の axis 値(other_content 等)→ UI の軸フィルタ値
export function catalogAxisToFilter(axis: string): AxisFilter | null {
  if (axis === "other_content") {
    return "other";
  }
  return (AXIS_FILTERS as readonly string[]).includes(axis) ? (axis as AxisFilter) : null;
}
