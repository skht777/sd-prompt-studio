import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { slotSeedsOptions } from "../hooks/api/presets";
import { useCatalogStore } from "../stores/catalogStore";
import { useSlotStore } from "../stores/slotStore";
import { useUiStore } from "../stores/uiStore";
import type { AxisFilter } from "../types/catalog";
import { EDITABLE_SLOTS, SLOT_LABELS } from "../types/slots";
import type { SlotAxis } from "../types/slots";
import { QualitySection } from "./QualitySection";
import { SlotSection } from "./SlotSection";
import { StarterPanel } from "./starter/StarterPanel";
import { deriveStarterMode } from "./starter/starterMode";
import { StyleDesigner } from "./StyleDesigner";

// スロット軸 → カタログのブラウズ軸(グループを持つコンテンツ軸のみ。
// expression/style は専用デザイナーが主導線、other は初回グループ被覆なしのため対象外)
const BROWSABLE_AXES: Partial<Record<SlotAxis, AxisFilter>> = {
  appearance: "appearance",
  attire: "attire",
  activity: "activity",
  nsfw_act: "nsfw_act",
  framing: "framing",
  location: "location",
  time_weather: "time_weather",
};

// スロットボード: 13 編集軸 + 品質(読取専用) + negative(手動追加)の15セクション(M2 設計 §4)
export function SlotBoard() {
  const slots = useSlotStore((s) => s.slots);
  const addTag = useSlotStore((s) => s.addTag);
  const removeTag = useSlotStore((s) => s.removeTag);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const moveUp = useSlotStore((s) => s.moveUp);
  const moveDown = useSlotStore((s) => s.moveDown);
  const browseAxis = useCatalogStore((s) => s.browseAxis);
  const seeds = useQuery(slotSeedsOptions());
  const setDesignerOpen = useUiStore((s) => s.setExpressionDesignerOpen);
  const [styleDesignerOpen, setStyleDesignerOpen] = useState(false);
  const starterCollapsed = useUiStore((s) => s.starterCollapsed);
  const starterExpanded = useUiStore((s) => s.starterExpanded);
  const starterMode = deriveStarterMode(slots, starterCollapsed, starterExpanded);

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
      <StarterPanel />
      <div className={starterMode === "panel" ? "opacity-40" : undefined}>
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
              ) : BROWSABLE_AXES[axis] === undefined ? undefined : (
                <button
                  type="button"
                  aria-label={`${SLOT_LABELS[axis]} をブラウズ`}
                  onClick={() => browseAxis(BROWSABLE_AXES[axis] as AxisFilter)}
                  className="cursor-pointer text-xs text-accent hover:underline"
                >
                  🧭 探す
                </button>
              )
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
      </div>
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
