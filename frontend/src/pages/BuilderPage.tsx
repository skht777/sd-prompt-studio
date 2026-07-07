import { PreviewPane } from "../components/PreviewPane";
import { SlotBoard } from "../components/SlotBoard";
import { TagCatalog } from "../components/TagCatalog";
import { useSlotStore } from "../stores/slotStore";
import { routeTag } from "../utils/slotRouting";

// ビルダー画面: カタログ | スロットボード | プレビュー の3カラム(builder モック準拠)
export default function BuilderPage() {
  const addTag = useSlotStore((s) => s.addTag);

  return (
    <div className="grid min-h-0 flex-1 grid-cols-[290px_1fr_400px]">
      <TagCatalog onSelect={(hit) => addTag(routeTag(hit), hit.name)} />
      <SlotBoard />
      <PreviewPane />
    </div>
  );
}
