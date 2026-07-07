// レシピの型(backend services/recipes.rs のレスポンスと対応)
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
}

export interface RecipeInput {
  name: string;
  model: string;
  memo: string;
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
}
