// レシピの型(backend services/recipes.rs のレスポンスと対応)
import type { LoraRef } from "./loras";
import type { SlotAxis, SlotTag } from "./slots";

export interface RecipeSummary {
  id: number;
  name: string;
  model: string;
  memo: string;
  created_at: string;
  updated_at: string;
}

export interface Recipe extends RecipeSummary {
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
  // 旧レシピは欠落し得るため省略可能(復元側は ?? [] で補う)
  loras?: LoraRef[];
}

export interface RecipeInput {
  name: string;
  model: string;
  memo: string;
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
  loras: LoraRef[];
}
