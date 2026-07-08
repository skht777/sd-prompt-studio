// 画風辞書の型(backend routers/presets.rs の /api/seeds/styles と対応。M3 設計 §6)

export interface ArtistBands {
  strong: number;
  moderate: number;
}

export interface StyleGuards {
  // LoRA 合計重みの上限(超過で lora-overload 警告。RuleSet が単一ソース)
  lora_max_total: number;
}

export interface StyleSeeds {
  media: string[];
  year: string[];
  bands: ArtistBands;
  guards: StyleGuards;
}
