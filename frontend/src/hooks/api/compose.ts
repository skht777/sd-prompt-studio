import { queryOptions } from "@tanstack/react-query";
import type { SlotAxis, SlotTag } from "../../types/slots";

// backend routers/compose.rs のレスポンスと対応
export interface ComposeResult {
  prompt: string;
  tokens: {
    total: number;
    per_tag: { tag: string; count: number }[];
    chunks: number[];
  };
}

// 空スロットを落とした {axis: [name…]} リクエストペイロードを作る(queryKey の安定化も兼ねる)
export function toComposePayload(slots: Record<SlotAxis, SlotTag[]>): Record<string, string[]> {
  return Object.fromEntries(
    Object.entries(slots)
      .filter(([, tags]) => tags.length > 0)
      .map(([axis, tags]) => [axis, tags.map((t) => t.name)]),
  );
}

async function fetchCompose(payload: Record<string, string[]>): Promise<ComposeResult> {
  const res = await fetch("/api/compose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ slots: payload }),
  });
  if (!res.ok) {
    throw new Error(`compose failed: ${res.status}`);
  }
  return (await res.json()) as ComposeResult;
}

export function composeOptions(payload: Record<string, string[]>) {
  return queryOptions({
    // オブジェクトの queryKey は TanStack Query がキー順に依存しないハッシュで安定化する
    queryKey: ["compose", payload],
    queryFn: () => fetchCompose(payload),
    enabled: Object.keys(payload).length > 0,
    // 打鍵・連続操作中に前回結果を保持してちらつきを防ぐ
    placeholderData: (prev: ComposeResult | undefined) => prev,
  });
}
