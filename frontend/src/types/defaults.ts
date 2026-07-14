// GET /api/defaults のレスポンス型(backend routers/defaults.rs の Out 型に対応)
export interface DefaultTag {
  name: string;
  ja: string | null;
  ja_source: string | null;
  post_count: number | null;
}

export interface DefaultGroup {
  label: string;
  tags: DefaultTag[];
}

export interface AxisDefaults {
  axis: string;
  groups: DefaultGroup[];
}
