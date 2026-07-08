// 表情辞書の型(backend routers/presets.rs の /api/seeds/expressions と対応)

export interface ExpressionPreset {
  id: string;
  emotion: string;
  label: string;
  intensity: number;
  tags: string[];
}

export interface PartGroup {
  id: string;
  label: string;
  tags: string[];
}

export interface ExpressionLink {
  trigger: string;
  tags: string[];
  reason: string;
}

export interface ExpressionGuards {
  max_tags: number;
  incoherent_pairs: [string, string][];
}

export interface ExpressionSeeds {
  presets: ExpressionPreset[];
  groups: PartGroup[];
  links: ExpressionLink[];
  guards: ExpressionGuards;
}
