import { SLOT_LABELS } from "../types/slots";
import type { SlotAxis, SlotTag } from "../types/slots";

interface SlotSectionProps {
  axis: SlotAxis;
  tags: SlotTag[];
  onRemove: (axis: SlotAxis, name: string) => void;
  onMoveUp: (axis: SlotAxis, index: number) => void;
  onMoveDown: (axis: SlotAxis, index: number) => void;
  /** 静的シードのトグルチップ(subject/rating 用) */
  suggestions?: string[];
  onSuggestion?: (axis: SlotAxis, name: string) => void;
}

export function SlotSection({
  axis,
  tags,
  onRemove,
  onMoveUp,
  onMoveDown,
  suggestions,
  onSuggestion,
}: SlotSectionProps) {
  return (
    <section className="border-b border-line/50 px-4 py-2" data-testid={`slot-${axis}`}>
      <h3 className="mb-1.5 text-xs font-bold text-muted">{SLOT_LABELS[axis]}</h3>
      {suggestions !== undefined && suggestions.length > 0 && (
        <div className="mb-1.5 flex flex-wrap gap-1">
          {suggestions.map((name) => {
            const isActive = tags.some((t) => t.name === name);
            return (
              <button
                key={name}
                type="button"
                aria-label={`${name} を${isActive ? "外す" : "追加"}`}
                onClick={() => onSuggestion?.(axis, name)}
                className={`cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] ${
                  isActive ? "border-accent bg-s3 text-fg" : "border-line text-muted hover:bg-s2"
                }`}
              >
                {name}
              </button>
            );
          })}
        </div>
      )}
      {tags.length === 0 ? (
        <p className="text-xs text-muted/60">カタログからタグを追加</p>
      ) : (
        <ul className="flex flex-wrap gap-1.5">
          {tags.map((tag, i) => (
            <li
              key={tag.name}
              className="flex items-center gap-1 rounded-lg border border-line bg-s2 px-2 py-1 text-xs"
            >
              <span className="font-mono">{tag.name}</span>
              <button
                type="button"
                aria-label={`${tag.name} を上へ`}
                disabled={i === 0}
                onClick={() => onMoveUp(axis, i)}
                className="cursor-pointer text-muted hover:text-fg disabled:cursor-default disabled:opacity-30"
              >
                ↑
              </button>
              <button
                type="button"
                aria-label={`${tag.name} を下へ`}
                disabled={i === tags.length - 1}
                onClick={() => onMoveDown(axis, i)}
                className="cursor-pointer text-muted hover:text-fg disabled:cursor-default disabled:opacity-30"
              >
                ↓
              </button>
              <button
                type="button"
                aria-label={`${tag.name} を削除`}
                onClick={() => onRemove(axis, tag.name)}
                className="cursor-pointer text-muted hover:text-error"
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
