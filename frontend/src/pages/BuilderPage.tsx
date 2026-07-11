import { useQuery } from "@tanstack/react-query";
import { ExpressionDesigner } from "../components/ExpressionDesigner";
import { ImportModal } from "../components/ImportModal";
import { PreviewPane } from "../components/PreviewPane";
import { RecipeListModal } from "../components/RecipeListModal";
import { SlotBoard } from "../components/SlotBoard";
import { TagCatalog } from "../components/TagCatalog";
import { slotSeedsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";
import { useUiStore } from "../stores/uiStore";
import { routeTag } from "../utils/slotRouting";

// ビルダー画面: カタログ | スロットボード | プレビュー の3カラム(builder モック準拠)
// ペイン跨ぎで開くモーダル(インポート/レシピ一覧/表情デザイナー)は uiStore で開閉を持ち、
// 描画はここに集約する(各ペインのローカル state を撤去した Tidy First リファクタ)
export default function BuilderPage() {
  const addTag = useSlotStore((s) => s.addTag);
  const seeds = useQuery(slotSeedsOptions());
  const importOpen = useUiStore((s) => s.importOpen);
  const recipeListOpen = useUiStore((s) => s.recipeListOpen);
  const designerOpen = useUiStore((s) => s.expressionDesignerOpen);
  const setImportOpen = useUiStore((s) => s.setImportOpen);
  const setRecipeListOpen = useUiStore((s) => s.setRecipeListOpen);
  const setDesignerOpen = useUiStore((s) => s.setExpressionDesignerOpen);

  return (
    <>
      <div className="grid min-h-0 flex-1 grid-cols-[290px_1fr_400px]">
        <TagCatalog onSelect={(hit) => addTag(routeTag(hit, seeds.data), hit.name)} />
        <SlotBoard />
        <PreviewPane />
      </div>
      {importOpen && <ImportModal onClose={() => setImportOpen(false)} />}
      {recipeListOpen && <RecipeListModal onClose={() => setRecipeListOpen(false)} />}
      {designerOpen && <ExpressionDesigner onClose={() => setDesignerOpen(false)} />}
    </>
  );
}
