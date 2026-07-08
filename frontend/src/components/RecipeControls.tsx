import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { createRecipe, updateRecipe } from "../hooks/api/recipes";
import { recipeSnapshot, useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";
import { RecipeListModal } from "./RecipeListModal";

// 空スロットを落としたレシピ保存用 slots(compose payload と同じ規則)
function toRecipeSlots(slots: Record<SlotAxis, SlotTag[]>): Partial<Record<SlotAxis, SlotTag[]>> {
  return Object.fromEntries(Object.entries(slots).filter(([, tags]) => tags.length > 0));
}

// ヘッダのレシピ操作(M2 設計 §8): レシピ名+未保存インジケータ+保存モーダル
export function RecipeControls() {
  const modelId = useSlotStore((s) => s.modelId);
  const slots = useSlotStore((s) => s.slots);
  const loras = useSlotStore((s) => s.loras);
  const recipeName = useSlotStore((s) => s.recipeName);
  const savedSnapshot = useSlotStore((s) => s.savedSnapshot);
  const [saveOpen, setSaveOpen] = useState(false);
  const [listOpen, setListOpen] = useState(false);

  // LoRA のみの新規ボードも「未保存」扱いにする(M3 設計 §7)
  const hasContent = Object.values(slots).some((tags) => tags.length > 0) || loras.length > 0;
  const isDirty =
    savedSnapshot === null ? hasContent : recipeSnapshot(modelId, slots, loras) !== savedSnapshot;

  return (
    <div className="flex items-center gap-2 text-xs">
      <span className="text-muted" data-testid="recipe-name">
        {recipeName ?? "無題"}
        {isDirty && (
          <span className="ml-1 text-warn" title="未保存の変更">
            ●
          </span>
        )}
      </span>
      <button
        type="button"
        onClick={() => setSaveOpen(true)}
        className="cursor-pointer rounded border border-line px-2 py-1 text-xs text-muted hover:bg-s2"
      >
        保存
      </button>
      <button
        type="button"
        onClick={() => setListOpen(true)}
        className="cursor-pointer rounded border border-line px-2 py-1 text-xs text-muted hover:bg-s2"
      >
        レシピ一覧
      </button>
      {saveOpen && <RecipeSaveModal onClose={() => setSaveOpen(false)} />}
      {listOpen && <RecipeListModal onClose={() => setListOpen(false)} />}
    </div>
  );
}

interface RecipeSaveModalProps {
  onClose: () => void;
}

// 保存モーダル: 新規は POST、開いているレシピ(recipeId あり)は PUT で上書き
function RecipeSaveModal({ onClose }: RecipeSaveModalProps) {
  const modelId = useSlotStore((s) => s.modelId);
  const slots = useSlotStore((s) => s.slots);
  const loras = useSlotStore((s) => s.loras);
  const recipeId = useSlotStore((s) => s.recipeId);
  const recipeName = useSlotStore((s) => s.recipeName);
  const recipeMemo = useSlotStore((s) => s.recipeMemo);
  const markSaved = useSlotStore((s) => s.markSaved);
  const [name, setName] = useState(recipeName ?? "");
  // 開いているレシピの memo を初期値にする(空で初期化すると上書き保存で memo が消える)
  const [memo, setMemo] = useState(recipeMemo);
  const queryClient = useQueryClient();
  const save = useMutation({
    mutationFn: () => {
      const input = {
        name: name.trim(),
        model: modelId ?? "",
        memo,
        slots: toRecipeSlots(slots),
        loras,
      };
      return recipeId === null ? createRecipe(input) : updateRecipe(recipeId, input);
    },
    onSuccess: (saved) => {
      markSaved(saved.id, saved.name, saved.memo);
      queryClient.invalidateQueries({ queryKey: ["recipes"] });
      onClose();
    },
  });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="レシピを保存"
    >
      <div className="w-[400px] max-w-[90vw] rounded-lg border border-line bg-s1 p-4">
        <h2 className="mb-2 text-sm font-bold">レシピを保存</h2>
        <label className="mb-2 block text-xs text-muted">
          レシピ名
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="mt-1 w-full rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          />
        </label>
        <label className="mb-2 block text-xs text-muted">
          メモ
          <input
            type="text"
            value={memo}
            onChange={(e) => setMemo(e.target.value)}
            className="mt-1 w-full rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          />
        </label>
        {save.isError && <p className="text-xs text-error">保存に失敗しました</p>}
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
            onClick={() => save.mutate()}
            disabled={name.trim() === "" || modelId === null || save.isPending}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            保存する
          </button>
        </div>
      </div>
    </div>
  );
}
