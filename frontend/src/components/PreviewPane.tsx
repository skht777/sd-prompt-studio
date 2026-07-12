import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { composeOptions, toComposePayload } from "../hooks/api/compose";
import { modelPresetsOptions } from "../hooks/api/presets";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { useSlotStore } from "../stores/slotStore";
import { useUiStore } from "../stores/uiStore";
import { BudgetBar } from "./BudgetBar";
import { WarningList } from "./WarningList";

type CopyState = "idle" | "copied" | "failed";

// クリップボード未対応(非セキュアコンテキスト)や許可拒否でも例外を漏らさない
async function copy(text: string, set: (s: CopyState) => void) {
  try {
    await navigator.clipboard.writeText(text);
    set("copied");
  } catch {
    set("failed");
  }
  setTimeout(() => set("idle"), 2000);
}

function copyLabel(state: CopyState) {
  return state === "copied"
    ? "コピーしました"
    : state === "failed"
      ? "コピーできませんでした"
      : "コピー";
}

// プレビューペイン: ポジ/ネガの直列化・X/75・コピー・推奨パラメータ(M2 設計 §4)
// スロット変更は 300ms debounce してから compose API を呼ぶ(結果をローカルで再計算しない)
export function PreviewPane() {
  const slots = useSlotStore((s) => s.slots);
  const modelId = useSlotStore((s) => s.modelId);
  const profile = useSlotStore((s) => s.profile);
  const loras = useSlotStore((s) => s.loras);
  const payload = useMemo(() => toComposePayload(slots), [slots]);
  const debouncedPayload = useDebouncedValue(payload, 300);
  const compose = useQuery(composeOptions(modelId, debouncedPayload, profile, loras));
  const presets = useQuery(modelPresetsOptions());
  const preset = presets.data?.find((p) => p.id === modelId);
  const [positiveCopy, setPositiveCopy] = useState<CopyState>("idle");
  const [negativeCopy, setNegativeCopy] = useState<CopyState>("idle");
  const setImportOpen = useUiStore((s) => s.setImportOpen);

  // placeholderData は enabled: false でも直前の成功 data を残すため、
  // 空ペイロード時は表示を明示的に空へ戻す(古い結果のコピー事故を防ぐ)。
  // LoRA のみ(スロット空)でもプレビューは生かす(§7 別レーン契約)
  const isEmpty = Object.keys(debouncedPayload).length === 0 && loras.length === 0;

  // 空ボードでは採点 UI(0/75 バー・空の警告・無効コピー)を出さず、将来の便益だけ 1 行示す(spec §2.4)。
  // ImportModal 等の描画は BuilderPage に集約済みなのでこの早期 return でモーダルは消えない
  if (isEmpty) {
    return (
      <aside className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto border-l border-line bg-s1 p-4">
        <p className="text-sm text-muted">
          種やタグを選ぶと、ここでトークン数とモデル向け文法を自動確認します
        </p>
      </aside>
    );
  }

  // ここに到達する時点で isEmpty は必ず false(空ボードは上の早期 return で返している)
  const prompt = compose.data?.prompt ?? "";
  const negative = compose.data?.negative ?? "";
  const total = compose.data?.tokens.total ?? 0;
  const negativeTotal = compose.data?.negative_tokens.total ?? 0;
  const chunkCount = compose.data?.tokens.chunks.length ?? 0;
  const perTag = compose.data?.tokens.per_tag ?? [];
  const loraSuffix = compose.data?.lora_suffix ?? "";

  // モデル切替時、placeholderData は新結果が届くまで旧モデルの結果を表示し続けるため、
  // isFetching/isPlaceholderData の間は「更新中」を示しコピーを封じる(古い結果のコピー事故を防ぐ)
  const isStale = compose.isPlaceholderData || compose.isFetching;
  // isStale 中(旧結果表示中)は警告も古い可能性があるため出さない(M2a のコピー保護と同方針)
  const warnings = isStale ? [] : (compose.data?.warnings ?? []);

  return (
    <aside className="flex h-full min-h-0 flex-col gap-3 overflow-y-auto border-l border-line bg-s1 p-4">
      <div className="flex items-baseline justify-between">
        <h2 className="text-xs font-bold text-muted">
          トークンバジェット
          {isStale && <span className="ml-2 text-xs text-muted">更新中…</span>}
        </h2>
        <div className="flex items-center gap-2">
          <span className="text-xs text-muted">チャンク {Math.max(chunkCount, 1)}</span>
          <button
            type="button"
            onClick={() => setImportOpen(true)}
            className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2"
          >
            インポート
          </button>
        </div>
      </div>
      <p
        className={`font-mono text-2xl ${total > 75 ? "text-error" : "text-fg"}`}
        data-testid="token-total"
      >
        {total} <span className="text-sm text-muted">/ 75</span>
      </p>
      <BudgetBar perTag={perTag} total={total} />
      <WarningList warnings={warnings} />
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-bold text-muted">ポジティブ</h2>
        <button
          type="button"
          onClick={() => copy(prompt, setPositiveCopy)}
          disabled={prompt === "" || isStale}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
        >
          {copyLabel(positiveCopy)}
        </button>
      </div>
      <p
        className="min-h-0 shrink-0 font-mono text-xs break-words whitespace-pre-wrap"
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
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-bold text-muted">
          ネガティブ(プリセット+手動){" "}
          <span className="font-mono font-normal" data-testid="negative-total">
            {negativeTotal} / 75
          </span>
        </h2>
        <button
          type="button"
          aria-label="ネガティブをコピー"
          onClick={() => copy(negative, setNegativeCopy)}
          disabled={negative === "" || isStale}
          className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
        >
          {copyLabel(negativeCopy)}
        </button>
      </div>
      <p
        className="min-h-0 shrink-0 font-mono text-xs break-words whitespace-pre-wrap text-muted"
        data-testid="negative-preview"
      >
        {negative === "" ? <span className="font-sans">—</span> : negative}
      </p>
      {loraSuffix !== "" && (
        <div>
          <div className="flex items-center justify-between">
            <h2 className="text-xs font-bold text-muted">LoRA(トークン計数外)</h2>
            <button
              type="button"
              aria-label="LoRA 込みでコピー"
              onClick={() => copy([prompt, loraSuffix].filter(Boolean).join(" "), setPositiveCopy)}
              disabled={isStale}
              className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2 disabled:cursor-default disabled:opacity-30"
            >
              LoRA 込みでコピー
            </button>
          </div>
          <p className="font-mono text-xs break-words text-muted" data-testid="lora-suffix">
            {loraSuffix}
          </p>
        </div>
      )}
      {preset !== undefined && (
        <div className="mt-auto">
          <h2 className="mb-1.5 text-xs font-bold text-muted">推奨生成パラメータ({preset.name})</h2>
          <div className="grid grid-cols-2 gap-1.5 text-xs">
            <div className="rounded border border-line bg-s2 px-2 py-1">
              CFG {preset.gen_params.cfg}
            </div>
            <div className="rounded border border-line bg-s2 px-2 py-1">
              Steps {preset.gen_params.steps}
            </div>
            <div className="rounded border border-line bg-s2 px-2 py-1">
              {preset.gen_params.sampler}
            </div>
            <div className="truncate rounded border border-line bg-s2 px-2 py-1">
              {preset.gen_params.notes === "" ? "—" : preset.gen_params.notes}
            </div>
          </div>
        </div>
      )}
    </aside>
  );
}
