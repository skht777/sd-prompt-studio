import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  deleteRecipe,
  duplicateRecipe,
  fetchRecipe,
  recipesListOptions,
} from "../hooks/api/recipes";
import { templatesOptions } from "../hooks/api/templates";
import { useSlotStore } from "../stores/slotStore";
import type { Template } from "../types/templates";

interface RecipeListModalProps {
  onClose: () => void;
}

// レシピ一覧モーダル(M2 設計 §8): 開く / 複製 / 削除(削除は即時 — M2b 最小形)
// + テンプレ(同梱)セクション(M5): 同梱の完成形プロンプトを読取専用で一覧し、開くとボードへ展開する
export function RecipeListModal({ onClose }: RecipeListModalProps) {
  const recipes = useQuery(recipesListOptions());
  const templates = useQuery(templatesOptions());
  const queryClient = useQueryClient();
  const setModel = useSlotStore((s) => s.setModel);
  const setSlots = useSlotStore((s) => s.setSlots);
  const setLoras = useSlotStore((s) => s.setLoras);
  const markSaved = useSlotStore((s) => s.markSaved);
  const resetRecipeMeta = useSlotStore((s) => s.resetRecipeMeta);

  // テンプレを開く: モデル切替 → スロット全置換 → LoRA なし → メタをリセット(user レシピではないため
  // 未保存の新規扱い。既存レシピの open のように markSaved は呼ばない)
  const openTemplate = (t: Template) => {
    setModel(t.target_preset);
    setSlots(
      Object.fromEntries(
        Object.entries(t.slots).map(([axis, tags]) => [
          axis,
          (tags ?? []).map((tag) => ({ name: tag.name })),
        ]),
      ),
    );
    setLoras([]);
    resetRecipeMeta();
    onClose();
  };

  // 開く: モデル切替 → スロット全置換 → LoRA 全置換 → メタ記録
  // (markSaved は set 適用後の状態を読むため、setLoras を先に呼ばないと開いた瞬間 dirty になる。
  //  古いレシピは loras が欠落し得るため ?? [] で補う)
  const open = useMutation({
    mutationFn: fetchRecipe,
    onSuccess: (recipe) => {
      setModel(recipe.model);
      setSlots(recipe.slots);
      setLoras(recipe.loras ?? []);
      markSaved(recipe.id, recipe.name, recipe.memo);
      onClose();
    },
  });
  const duplicate = useMutation({
    mutationFn: duplicateRecipe,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["recipes"] }),
  });
  const remove = useMutation({
    mutationFn: deleteRecipe,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["recipes"] }),
  });

  const items = recipes.data ?? [];
  // open/duplicate/remove は行 id に紐づかない共有 useMutation のため、pending 中の対象行は
  // variables(渡した id)が一致するかで判定する(素の isPending だと全行が disabled になる)
  const isMutationFailed = open.isError || duplicate.isError || remove.isError;
  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="レシピ一覧"
    >
      <div className="max-h-[70vh] w-[560px] max-w-[90vw] overflow-y-auto rounded-lg border border-line bg-s1 p-4">
        <div className="mb-2 flex items-center justify-between">
          <h2 className="text-sm font-bold">レシピ一覧</h2>
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
        </div>
        <div className="mb-3">
          <h3 className="mb-1.5 text-xs font-bold text-muted">テンプレ(同梱)</h3>
          {templates.isError && <p className="text-xs text-error">テンプレの取得に失敗しました</p>}
          {(templates.data ?? []).length > 0 && (
            <ul className="flex flex-col gap-1.5">
              {(templates.data ?? []).map((t) => (
                <li key={t.id} className="rounded border border-line bg-s2 px-2 py-1.5 text-xs">
                  <button
                    type="button"
                    aria-label={`${t.label} を開く`}
                    onClick={() => openTemplate(t)}
                    className="flex w-full cursor-pointer items-center gap-2 text-left"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-bold text-fg">{t.label}</p>
                      <p className="truncate text-muted">{t.description}</p>
                    </div>
                    <span className="shrink-0 rounded-full border border-line px-1.5 font-mono text-[11px] text-muted">
                      {t.target_preset}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
        {recipes.isError && <p className="text-xs text-error">一覧の取得に失敗しました</p>}
        {isMutationFailed && <p className="text-xs text-error">操作に失敗しました</p>}
        {items.length === 0 && !recipes.isError ? (
          <p className="text-xs text-muted">保存されたレシピはまだありません</p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {items.map((r) => {
              const isRowPending =
                (open.isPending && open.variables === r.id) ||
                (duplicate.isPending && duplicate.variables === r.id) ||
                (remove.isPending && remove.variables === r.id);
              return (
                <li
                  key={r.id}
                  className="flex items-center gap-2 rounded border border-line bg-s2 px-2 py-1.5 text-xs"
                >
                  <div className="min-w-0 flex-1">
                    <p className="truncate font-bold text-fg">{r.name}</p>
                    <p className="truncate text-muted">
                      {r.model} ・ {r.updated_at}
                      {r.memo !== "" && (
                        <span>
                          {" "}
                          ・ <span>{r.memo}</span>
                        </span>
                      )}
                    </p>
                  </div>
                  <button
                    type="button"
                    aria-label={`${r.name} を開く`}
                    onClick={() => open.mutate(r.id)}
                    disabled={isRowPending}
                    className="cursor-pointer rounded border border-accent/60 px-2 py-0.5 text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
                  >
                    開く
                  </button>
                  <button
                    type="button"
                    aria-label={`${r.name} を複製`}
                    onClick={() => duplicate.mutate(r.id)}
                    disabled={isRowPending}
                    className="cursor-pointer rounded border border-line px-2 py-0.5 text-muted hover:bg-s3 disabled:cursor-default disabled:opacity-30"
                  >
                    複製
                  </button>
                  <button
                    type="button"
                    aria-label={`${r.name} を削除`}
                    onClick={() => remove.mutate(r.id)}
                    disabled={isRowPending}
                    className="cursor-pointer rounded border border-line px-2 py-0.5 text-muted hover:text-error disabled:cursor-default disabled:opacity-30"
                  >
                    削除
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
