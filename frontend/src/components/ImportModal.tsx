import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { fetchDecompose } from "../hooks/api/decompose";
import { useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";

interface ImportModalProps {
  onClose: () => void;
}

// 既存プロンプトの取り込みモーダル(M2 設計 §7): decompose API → setSlots で全置換
export function ImportModal({ onClose }: ImportModalProps) {
  const [text, setText] = useState("");
  const modelId = useSlotStore((s) => s.modelId);
  const setSlots = useSlotStore((s) => s.setSlots);
  const setLoras = useSlotStore((s) => s.setLoras);
  const resetRecipeMeta = useSlotStore((s) => s.resetRecipeMeta);
  const decompose = useMutation({
    mutationFn: () => fetchDecompose(modelId ?? "", text),
    onSuccess: (result) => {
      setSlots(result.slots as Partial<Record<SlotAxis, SlotTag[]>>);
      // 取り込み = 新規扱いの一部として LoRA もクリアする(別のプロンプトの取り込みのため)
      setLoras([]);
      // 別のプロンプトの取り込みなので、開いていたレシピへの上書き事故を防ぐため新規扱いにする
      resetRecipeMeta();
    },
  });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="プロンプトをインポート"
    >
      <div className="w-[560px] max-w-[90vw] rounded-lg border border-line bg-s1 p-4">
        <h2 className="mb-2 text-sm font-bold">プロンプトをインポート</h2>
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="既存のプロンプトを貼り付け(カンマ区切り。重み記法・BREAK・<lora:…> に対応)"
          className="h-32 w-full rounded border border-line bg-s2 p-2 font-mono text-xs"
        />
        {decompose.isError && <p className="mt-2 text-xs text-error">取り込みに失敗しました</p>}
        {decompose.isSuccess && (
          <div className="mt-2 text-xs text-muted">
            <p className="text-ok">スロットへ反映しました</p>
            {decompose.data.warnings.length > 0 && (
              <ul className="mt-1 list-inside list-disc text-warn">
                {decompose.data.warnings.map((w) => (
                  <li key={w.message}>{w.message}</li>
                ))}
              </ul>
            )}
            {decompose.data.notes.length > 0 && (
              <ul className="mt-1 list-inside list-disc">
                {decompose.data.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            )}
          </div>
        )}
        <div className="mt-3 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
          <button
            type="button"
            onClick={() => decompose.mutate()}
            disabled={text.trim() === "" || modelId === null || decompose.isPending}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            取り込む
          </button>
        </div>
      </div>
    </div>
  );
}
