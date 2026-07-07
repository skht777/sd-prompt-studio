import { queryOptions } from "@tanstack/react-query";
import type { SlotAxis, SlotTag } from "../../types/slots";
import type { ComposeWarning, OutputProfile } from "../../types/validate";

// backend routers/compose.rs (M2b v2.1) のレスポンスと対応
export interface ComposeResult {
  prompt: string;
  negative: string;
  tokens: {
    total: number;
    per_tag: { tag: string; count: number }[];
    chunks: number[];
  };
  negative_tokens: {
    total: number;
    chunks: number[];
  };
  warnings: ComposeWarning[];
}

export type ComposePayload = Record<string, { name: string; weight?: number }[]>;

// 空スロットを落とした {axis: [{name, weight?}]} リクエストペイロードを作る
// (weight は定義時のみ載せる — queryKey の安定化も兼ねる)
export function toComposePayload(slots: Record<SlotAxis, SlotTag[]>): ComposePayload {
  return Object.fromEntries(
    Object.entries(slots)
      .filter(([, tags]) => tags.length > 0)
      .map(([axis, tags]) => [
        axis,
        tags.map((t) =>
          t.weight === undefined ? { name: t.name } : { name: t.name, weight: t.weight },
        ),
      ]),
  );
}

async function fetchCompose(
  model: string,
  payload: ComposePayload,
  profile: OutputProfile,
): Promise<ComposeResult> {
  const res = await fetch("/api/compose", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ model, profile, slots: payload }),
  });
  if (!res.ok) {
    throw new Error(`compose failed: ${res.status}`);
  }
  return (await res.json()) as ComposeResult;
}

export function composeOptions(
  model: string | null,
  payload: ComposePayload,
  profile: OutputProfile,
) {
  return queryOptions({
    // オブジェクトの queryKey は TanStack Query がキー順に依存しないハッシュで安定化する
    queryKey: ["compose", model, profile, payload],
    queryFn: () => fetchCompose(model ?? "", payload, profile),
    enabled: model !== null && Object.keys(payload).length > 0,
    // 打鍵・連続操作中に前回結果を保持してちらつきを防ぐ
    placeholderData: (prev: ComposeResult | undefined) => prev,
  });
}
