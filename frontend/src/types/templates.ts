import type { SlotAxis } from "./slots";

export interface TemplateTag {
  name: string;
  ja: string | null;
  ja_source: string | null;
}

// GET /api/templates のレスポンス型(backend routers/templates.rs の Out 型に対応)
export interface Template {
  id: string;
  label: string;
  description: string;
  target_preset: string;
  slots: Partial<Record<SlotAxis, TemplateTag[]>>;
}
