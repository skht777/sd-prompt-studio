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

export interface TagHit {
  name: string;
  ja: string | null;
  ja_source: "seed" | "manual" | "machine" | null;
  axis: string | null;
  category: number;
  post_count: number;
  matched_via: "name" | "ja" | "alias";
}
