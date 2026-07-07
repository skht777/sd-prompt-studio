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

// SlotBoard に表示する編集可能スロット(§2.1 順の13軸。quality/negative は特殊セクション)
export const EDITABLE_SLOTS = [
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

// バックエンドからの axis 文字列を SlotAxis に絞り込む(warning targets / decompose slots 用)
export function isSlotAxis(value: string): value is SlotAxis {
  return (SLOT_AXES as readonly string[]).includes(value);
}
