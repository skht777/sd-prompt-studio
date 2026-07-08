import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { createLora } from "../hooks/api/loras";
import type { Lora, LoraRef } from "../types/loras";
import type { StyleGuards } from "../types/styles";

interface LoraPaneProps {
  registered: Lora[];
  selected: LoraRef[];
  guards: StyleGuards;
  onAdd: (lora: Lora) => void;
  onWeightChange: (name: string, field: "model_weight" | "clip_weight", value: number) => void;
  onRemove: (name: string) => void;
  onInjectTrigger: (triggerWords: string) => void;
}

// LoRA ペイン(StyleDesigner の右下カード。M3b 設計): 登録済み一覧(追加/トリガー投入)+
// 選択済み一覧(重み編集/削除)+ 合計表示 + 登録フォーム
export function LoraPane({
  registered,
  selected,
  guards,
  onAdd,
  onWeightChange,
  onRemove,
  onInjectTrigger,
}: LoraPaneProps) {
  const totalModelWeight = selected.reduce((sum, l) => sum + l.model_weight, 0);
  const isOverGuard = totalModelWeight > guards.lora_max_total;

  return (
    <div className="rounded-lg border border-line bg-bg p-3">
      <h3 className="mb-2 text-xs font-bold text-muted">LoRA スロット({selected.length})</h3>
      <ul className="mb-2 flex flex-col gap-1">
        {registered.map((lora) => {
          const isSelected = selected.some((l) => l.name === lora.name);
          return (
            <li
              key={lora.id}
              className="flex items-center gap-2 rounded border border-line bg-s2 px-2 py-1 text-xs"
            >
              <span className="min-w-0 flex-1 truncate font-mono">{lora.name}</span>
              <span className="font-mono text-[11px] text-muted">
                mw:{lora.model_weight} cw:{lora.clip_weight}
              </span>
              {lora.trigger_words !== "" && (
                <button
                  type="button"
                  onClick={() => onInjectTrigger(lora.trigger_words)}
                  className="cursor-pointer text-[11px] text-accent hover:underline"
                >
                  トリガーを投入
                </button>
              )}
              <button
                type="button"
                aria-label={`${lora.name} を追加`}
                disabled={isSelected}
                onClick={() => onAdd(lora)}
                className="cursor-pointer rounded border border-accent/60 px-1.5 py-0.5 text-[11px] text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
              >
                追加
              </button>
            </li>
          );
        })}
      </ul>
      {selected.length > 0 && (
        <ul className="mb-2 flex flex-col gap-1.5">
          {selected.map((lora) => (
            <li key={lora.name} className="rounded border border-line bg-s2 px-2 py-1.5 text-xs">
              <div className="mb-1 flex items-center justify-between">
                <span className="truncate font-mono">{lora.name}</span>
                <button
                  type="button"
                  aria-label={`${lora.name} を削除`}
                  onClick={() => onRemove(lora.name)}
                  className="cursor-pointer text-muted hover:text-error"
                >
                  削除
                </button>
              </div>
              <div className="flex gap-2">
                <label className="flex items-center gap-1 text-[11px] text-muted">
                  model
                  <input
                    type="number"
                    aria-label={`${lora.name} のmodel weight`}
                    min={0}
                    max={2}
                    step={0.05}
                    value={lora.model_weight}
                    onChange={(e) =>
                      onWeightChange(lora.name, "model_weight", Number(e.target.value))
                    }
                    className="w-16 rounded border border-line bg-bg px-1 py-0.5 font-mono"
                  />
                </label>
                <label className="flex items-center gap-1 text-[11px] text-muted">
                  clip
                  <input
                    type="number"
                    aria-label={`${lora.name} のclip weight`}
                    min={0}
                    max={2}
                    step={0.05}
                    value={lora.clip_weight}
                    onChange={(e) =>
                      onWeightChange(lora.name, "clip_weight", Number(e.target.value))
                    }
                    className="w-16 rounded border border-line bg-bg px-1 py-0.5 font-mono"
                  />
                </label>
              </div>
            </li>
          ))}
        </ul>
      )}
      <p className={`mb-2 text-[11px] ${isOverGuard ? "text-warn" : "text-muted"}`}>
        Σmw {totalModelWeight.toFixed(2)} / {guards.lora_max_total}
      </p>
      <LoraRegisterForm />
    </div>
  );
}

// LoRA 登録フォーム(name/trigger_words/model_weight/clip_weight)。
// 登録は選択状態と独立のためミューテーションをここに閉じ込め、成功時に一覧を invalidate する
function LoraRegisterForm() {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [triggerWords, setTriggerWords] = useState("");
  const [modelWeight, setModelWeight] = useState(0.7);
  const [clipWeight, setClipWeight] = useState(0.4);

  const register = useMutation({
    mutationFn: createLora,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["loras"] });
      setName("");
      setTriggerWords("");
      setModelWeight(0.7);
      setClipWeight(0.4);
    },
  });

  return (
    <div className="flex flex-col gap-1.5 border-t border-line pt-2">
      <input
        type="text"
        aria-label="LoRA 名"
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder="LoRA 名"
        className="rounded border border-line bg-s2 px-2 py-1 font-mono text-xs"
      />
      <input
        type="text"
        aria-label="トリガーワード"
        value={triggerWords}
        onChange={(e) => setTriggerWords(e.target.value)}
        placeholder="トリガーワード(カンマ区切り)"
        className="rounded border border-line bg-s2 px-2 py-1 font-mono text-xs"
      />
      <div className="flex gap-2">
        <label className="flex flex-1 items-center gap-1 text-[11px] text-muted">
          model
          <input
            type="number"
            aria-label="登録モデル重み"
            min={0}
            max={2}
            step={0.05}
            value={modelWeight}
            onChange={(e) => setModelWeight(Number(e.target.value))}
            className="w-full rounded border border-line bg-s2 px-1 py-0.5 font-mono"
          />
        </label>
        <label className="flex flex-1 items-center gap-1 text-[11px] text-muted">
          clip
          <input
            type="number"
            aria-label="登録クリップ重み"
            min={0}
            max={2}
            step={0.05}
            value={clipWeight}
            onChange={(e) => setClipWeight(Number(e.target.value))}
            className="w-full rounded border border-line bg-s2 px-1 py-0.5 font-mono"
          />
        </label>
      </div>
      {register.isError && <p className="text-xs text-error">登録に失敗しました</p>}
      <button
        type="button"
        disabled={name.trim() === "" || register.isPending}
        onClick={() =>
          register.mutate({
            name: name.trim(),
            trigger_words: triggerWords.trim(),
            model_weight: modelWeight,
            clip_weight: clipWeight,
            memo: "",
          })
        }
        className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
      >
        LoRA を登録
      </button>
    </div>
  );
}
