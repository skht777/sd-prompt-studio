// 検証エンジンの型(backend services/validate.rs のレスポンスと対応)

export type Severity = "error" | "warning" | "info";

export interface WarningTarget {
  axis: string;
  tag: string;
}

export type Fix =
  | { action: "remove_tags"; targets: WarningTarget[] }
  | { action: "replace_tag"; target: WarningTarget; to: { name: string; weight?: number } }
  | { action: "choose_remove"; options: WarningTarget[] };

// slotStore.applyFix が機械適用できるアクション(choose_remove はユーザー選択のため UI が扱う)
export type AutoFix = Extract<Fix, { action: "remove_tags" | "replace_tag" }>;

export interface ComposeWarning {
  rule: string;
  severity: Severity;
  message: string;
  targets: WarningTarget[];
  fix?: Fix;
}

// 出力先プロファイル(spec-product §2.4。truncate のみ切り捨て系 = 警告が error に昇格)
export const OUTPUT_PROFILES = [
  { id: "a1111", label: "A1111/Forge" },
  { id: "comfyui", label: "ComfyUI" },
  { id: "truncate", label: "75切り捨て系" },
] as const;

export type OutputProfile = (typeof OUTPUT_PROFILES)[number]["id"];

// 「無視」のセッション内 dismiss キー(rule + 対象。M2 設計 §6)
export function warningKey(w: ComposeWarning): string {
  return `${w.rule}|${w.targets.map((t) => `${t.axis}:${t.tag}`).join(",")}`;
}
