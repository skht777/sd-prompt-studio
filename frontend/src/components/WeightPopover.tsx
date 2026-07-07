import { useSlotStore } from "../stores/slotStore";
import type { SlotAxis, SlotTag } from "../types/slots";

interface WeightPopoverProps {
  axis: SlotAxis;
  tag: SlotTag;
  onClose: () => void;
}

// 重み編集ポップオーバー: スライダー 0.5〜1.5(0.05刻み)+ リセット(spec-product §3.1 / M2 設計 §4)
export function WeightPopover({ axis, tag, onClose }: WeightPopoverProps) {
  const setWeight = useSlotStore((s) => s.setWeight);
  const value = tag.weight ?? 1;

  return (
    <div className="absolute top-full left-0 z-10 mt-1 w-56 rounded-lg border border-line bg-s2 p-3 shadow-lg">
      <div className="mb-1 flex items-center justify-between gap-2">
        <span className="truncate font-mono text-xs">{tag.name}</span>
        <span className="font-mono text-xs text-accent">{value.toFixed(2)}</span>
      </div>
      <input
        type="range"
        min={0.5}
        max={1.5}
        step={0.05}
        value={value}
        aria-label={`${tag.name} の重み`}
        onChange={(e) => setWeight(axis, tag.name, Number(e.target.value))}
        className="w-full cursor-pointer"
      />
      <div className="mt-1 flex justify-between">
        <button
          type="button"
          onClick={() => setWeight(axis, tag.name, undefined)}
          className="cursor-pointer text-xs text-muted hover:text-fg"
        >
          リセット
        </button>
        <button
          type="button"
          onClick={onClose}
          className="cursor-pointer text-xs text-muted hover:text-fg"
        >
          閉じる
        </button>
      </div>
    </div>
  );
}
