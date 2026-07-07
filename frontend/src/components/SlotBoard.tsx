import { useSlotStore } from "../stores/slotStore";
import { VISIBLE_SLOTS } from "../types/slots";
import { SlotSection } from "./SlotSection";

// スロットボード: M1c で到達可能な11スロットを固定表示(空でも表示。spec §4)
export function SlotBoard() {
  const slots = useSlotStore((s) => s.slots);
  const removeTag = useSlotStore((s) => s.removeTag);
  const moveUp = useSlotStore((s) => s.moveUp);
  const moveDown = useSlotStore((s) => s.moveDown);

  return (
    <div className="min-h-0 overflow-y-auto">
      {VISIBLE_SLOTS.map((axis) => (
        <SlotSection
          key={axis}
          axis={axis}
          tags={slots[axis]}
          onRemove={removeTag}
          onMoveUp={moveUp}
          onMoveDown={moveDown}
        />
      ))}
    </div>
  );
}
