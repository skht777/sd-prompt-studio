import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { slotSeedsOptions } from "../hooks/api/presets";
import { useSlotStore } from "../stores/slotStore";
import { EDITABLE_SLOTS } from "../types/slots";
import type { SlotAxis } from "../types/slots";
import { ExpressionDesigner } from "./ExpressionDesigner";
import { QualitySection } from "./QualitySection";
import { SlotSection } from "./SlotSection";
import { StyleDesigner } from "./StyleDesigner";

// スロットボード: 13 編集軸 + 品質(読取専用) + negative(手動追加)の15セクション(M2 設計 §4)
export function SlotBoard() {
  const slots = useSlotStore((s) => s.slots);
  const addTag = useSlotStore((s) => s.addTag);
  const removeTag = useSlotStore((s) => s.removeTag);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const moveUp = useSlotStore((s) => s.moveUp);
  const moveDown = useSlotStore((s) => s.moveDown);
  const seeds = useQuery(slotSeedsOptions());
  const [designerOpen, setDesignerOpen] = useState(false);
  const [styleDesignerOpen, setStyleDesignerOpen] = useState(false);

  // シードチップのトグル。rating は単一選択(general と explicit の同居は矛盾するため)
  const toggleSeed = (axis: SlotAxis, name: string) => {
    if (slots[axis].some((t) => t.name === name)) {
      removeTag(axis, name);
    } else if (axis === "rating") {
      replaceSlot(axis, [{ name }]);
    } else {
      addTag(axis, name);
    }
  };

  const suggestionsFor = (axis: SlotAxis): string[] | undefined => {
    if (axis === "subject") {
      return seeds.data?.subject;
    }
    if (axis === "rating") {
      return seeds.data?.rating;
    }
    return undefined;
  };

  return (
    <div className="min-h-0 overflow-y-auto">
      {EDITABLE_SLOTS.map((axis) => (
        <SlotSection
          key={axis}
          axis={axis}
          tags={slots[axis]}
          onRemove={removeTag}
          onMoveUp={moveUp}
          onMoveDown={moveDown}
          suggestions={suggestionsFor(axis)}
          onSuggestion={toggleSeed}
          headerAction={
            axis === "expression" ? (
              <button
                type="button"
                onClick={() => setDesignerOpen(true)}
                className="cursor-pointer text-xs text-accent hover:underline"
              >
                🎭 表情デザイナー
              </button>
            ) : axis === "style" ? (
              <button
                type="button"
                onClick={() => setStyleDesignerOpen(true)}
                className="cursor-pointer text-xs text-accent hover:underline"
              >
                🎨 画風デザイナー
              </button>
            ) : undefined
          }
        />
      ))}
      <QualitySection />
      <SlotSection
        axis="negative"
        tags={slots.negative}
        onRemove={removeTag}
        onMoveUp={moveUp}
        onMoveDown={moveDown}
      />
      <NegativeInput onAdd={(name) => addTag("negative", name)} />
      {designerOpen && <ExpressionDesigner onClose={() => setDesignerOpen(false)} />}
      {styleDesignerOpen && <StyleDesigner onClose={() => setStyleDesignerOpen(false)} />}
    </div>
  );
}

interface NegativeInputProps {
  onAdd: (name: string) => void;
}

// negative の手動追加(カタログ経由では negative に投入できないため自由入力を置く)
function NegativeInput({ onAdd }: NegativeInputProps) {
  const [value, setValue] = useState("");
  return (
    <input
      type="text"
      value={value}
      placeholder="ネガティブタグを追加(Enter)"
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        // IME 変換確定の Enter では投入しない(日本語入力対応)
        if (e.nativeEvent.isComposing) {
          return;
        }
        if (e.key === "Enter" && value.trim() !== "") {
          onAdd(value.trim());
          setValue("");
        }
      }}
      className="mx-4 my-2 w-[calc(100%-2rem)] rounded border border-line bg-s2 px-2 py-1 text-xs"
    />
  );
}
