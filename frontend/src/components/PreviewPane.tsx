import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { composeOptions, toComposePayload } from "../hooks/api/compose";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { useSlotStore } from "../stores/slotStore";

// プレビューペイン: X/75 カウンタ + チャンク数 + 直列化文字列 + コピー(spec §4)
// スロット変更は 300ms debounce してから compose API を呼ぶ(結果をローカルで再計算しない)
export function PreviewPane() {
  const slots = useSlotStore((s) => s.slots);
  const modelId = useSlotStore((s) => s.modelId);
  const payload = useMemo(() => toComposePayload(slots), [slots]);
  const debouncedPayload = useDebouncedValue(payload, 300);
  const compose = useQuery(composeOptions(modelId, debouncedPayload));
  const [copyState, setCopyState] = useState<"idle" | "copied" | "failed">("idle");

  // placeholderData は enabled: false でも直前の成功 data を残すため、
  // 空ペイロード時は表示を明示的に空へ戻す(古い結果のコピー事故を防ぐ)
  const isEmpty = Object.keys(debouncedPayload).length === 0;
  const prompt = isEmpty ? "" : (compose.data?.prompt ?? "");
  const total = isEmpty ? 0 : (compose.data?.tokens.total ?? 0);
  const chunkCount = isEmpty ? 0 : (compose.data?.tokens.chunks.length ?? 0);

  // クリップボード未対応(非セキュアコンテキスト)や許可拒否でも例外を漏らさない
  const copyPrompt = async () => {
    try {
      await navigator.clipboard.writeText(prompt);
      setCopyState("copied");
    } catch {
      setCopyState("failed");
    }
    setTimeout(() => setCopyState("idle"), 2000);
  };

  return (
    <aside className="flex h-full min-h-0 flex-col gap-3 border-l border-line bg-s1 p-4">
      <div className="flex items-baseline justify-between">
        <h2 className="text-xs font-bold text-muted">トークンバジェット</h2>
        <span className="text-xs text-muted">チャンク {Math.max(chunkCount, 1)}</span>
      </div>
      <p
        className={`font-mono text-2xl ${total > 75 ? "text-error" : "text-fg"}`}
        data-testid="token-total"
      >
        {total} <span className="text-sm text-muted">/ 75</span>
      </p>
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-bold text-muted">ポジティブ</h2>
        <button
          type="button"
          onClick={copyPrompt}
          disabled={prompt === ""}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
        >
          {copyState === "copied"
            ? "コピーしました"
            : copyState === "failed"
              ? "コピーできませんでした"
              : "コピー"}
        </button>
      </div>
      <p
        className="min-h-0 flex-1 overflow-y-auto font-mono text-xs break-words whitespace-pre-wrap"
        data-testid="prompt-preview"
      >
        {prompt === "" ? (
          <span className="font-sans text-muted">
            タグを追加するとここに直列化結果が表示されます
          </span>
        ) : (
          prompt
        )}
      </p>
    </aside>
  );
}
