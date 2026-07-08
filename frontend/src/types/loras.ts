// LoRA の型(backend services/loras.rs のレスポンスと対応。M3 設計 §7)
// - LoraRef はプロンプトへの参照(compose リクエスト・レシピ保存で共用)
// - Lora は登録エンティティ(user.sqlite の CRUD 対象)

export interface LoraRef {
  name: string;
  model_weight: number;
  clip_weight: number;
}

export interface Lora extends LoraRef {
  id: number;
  trigger_words: string;
  memo: string;
  created_at: string;
  updated_at: string;
}

export interface LoraInput {
  name: string;
  trigger_words: string;
  model_weight: number;
  clip_weight: number;
  memo: string;
}
