import type { LoraRef } from "../../types/loras";
import type { SlotAxis, SlotTag } from "../../types/slots";

// backend routers/export.rs (M4b) のリクエスト/レスポンスと対応
export type ExportFormat = "text" | "wildcard" | "json";

export interface ExportRequest {
  model: string;
  slots: Partial<Record<SlotAxis, SlotTag[]>>;
  loras: LoraRef[];
  format: ExportFormat;
  // format=json の recipe.json にのみ使う(未保存ボードでは省略)
  name?: string;
  // フロント付与の ISO 8601(backend は時刻を生成しない)
  exported_at?: string;
}

export interface ExportResult {
  files: Record<string, string>;
  notes: string[];
}

export async function fetchExport(req: ExportRequest): Promise<ExportResult> {
  const res = await fetch("/api/export", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(req),
  });
  if (!res.ok) {
    throw new Error(`export failed: ${res.status}`);
  }
  return (await res.json()) as ExportResult;
}
