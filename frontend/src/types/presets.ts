// モデルプリセットの型(backend routers/presets.rs のレスポンスと対応)

export interface GenParams {
  cfg: string;
  steps: string;
  sampler: string;
  notes: string;
}

export interface ModelPreset {
  id: string;
  arch: string;
  name: string;
  slot_order: string[];
  quality_tags: string;
  quality_position: "tail" | "head" | "both";
  negative_preset: string;
  year_tags: string[];
  gen_params: GenParams;
  emphasis_policy: string;
  tag_format: string;
}

export interface SlotSeeds {
  subject: string[];
  rating: string[];
}
