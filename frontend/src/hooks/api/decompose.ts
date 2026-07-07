// backend routers/decompose.rs のリクエスト/レスポンスと対応
import type { ComposeWarning } from "../../types/validate";

export interface DecomposeResult {
  slots: Record<string, { name: string; weight?: number }[]>;
  notes: string[];
  // escape ルール(取り込み時に自動修正済み・fix なし)の通知
  warnings: ComposeWarning[];
}

export async function fetchDecompose(model: string, text: string): Promise<DecomposeResult> {
  const res = await fetch("/api/decompose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ model, text }),
  });
  if (!res.ok) {
    throw new Error(`decompose failed: ${res.status}`);
  }
  return (await res.json()) as DecomposeResult;
}
