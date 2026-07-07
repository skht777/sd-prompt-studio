import { useQuery } from "@tanstack/react-query";
import { modelPresetsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";

// 品質スロット: プリセット自動・読取専用(モックの「品質(プリセット自動)」準拠)
export function QualitySection() {
  const modelId = useSlotStore((s) => s.modelId);
  const presets = useQuery(modelPresetsOptions());
  const preset = presets.data?.find((p) => p.id === modelId);
  // backend の split_tags と同じ規則(", " 固定にしない)
  const tags =
    preset === undefined
      ? []
      : preset.quality_tags
          .split(",")
          .map((t) => t.trim())
          .filter((t) => t !== "");

  return (
    <section className="border-b border-line/50 px-4 py-2 opacity-85" data-testid="slot-quality">
      <h3 className="mb-1.5 text-xs font-bold text-muted">品質(プリセット自動)</h3>
      {tags.length === 0 ? (
        <p className="text-xs text-muted/60">モデルを選択してください</p>
      ) : (
        <ul className="flex flex-wrap gap-1.5">
          {tags.map((t) => (
            <li key={t} className="rounded-lg border border-line bg-s2 px-2 py-1 font-mono text-xs">
              {t}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
