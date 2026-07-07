// スロット構造の型(spec-product §2.1 の15スロットの定義順。
// 直列化順の決定はバックエンド compose の責務で、フロントはこの順序に依存しない)

export const SLOT_AXES = [
  "subject",
  "character",
  "rating",
  "appearance",
  "expression",
  "attire",
  "activity",
  "nsfw_act",
  "framing",
  "location",
  "time_weather",
  "style",
  "quality",
  "negative",
  "other",
] as const;

export type SlotAxis = (typeof SLOT_AXES)[number];

// M1c の SlotBoard に表示するスロット(カタログから自動振り分けで到達可能な11軸。
// subject/rating は静的シード未整備、quality/negative はプリセット駆動のため M2a で追加)
export const VISIBLE_SLOTS = [
  "character",
  "appearance",
  "expression",
  "attire",
  "activity",
  "nsfw_act",
  "framing",
  "location",
  "time_weather",
  "style",
  "other",
] as const satisfies readonly SlotAxis[];

export const SLOT_LABELS: Record<SlotAxis, string> = {
  subject: "主体",
  character: "キャラクター",
  rating: "レーティング",
  appearance: "容姿",
  expression: "表情",
  attire: "服装",
  activity: "行為",
  nsfw_act: "NSFW",
  framing: "構図",
  location: "ロケーション",
  time_weather: "時間・天候",
  style: "画風",
  quality: "品質",
  negative: "ネガティブ",
  other: "その他",
};

// weight: 0.5〜1.5(UI 制約)。undefined/1.0 は直列化で素通し(M2 設計 §2)
export interface SlotTag {
  name: string;
  weight?: number;
}
