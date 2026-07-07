import { create } from "zustand";
import { SLOT_AXES } from "../types/slots";
import type { SlotAxis, SlotTag } from "../types/slots";

interface SlotState {
  slots: Record<SlotAxis, SlotTag[]>;
  addTag: (axis: SlotAxis, name: string) => void;
  removeTag: (axis: SlotAxis, name: string) => void;
  moveUp: (axis: SlotAxis, index: number) => void;
  moveDown: (axis: SlotAxis, index: number) => void;
  modelId: string | null;
  setModel: (id: string) => void;
  setWeight: (axis: SlotAxis, name: string, weight: number | undefined) => void;
  replaceSlot: (axis: SlotAxis, tags: SlotTag[]) => void;
}

export function emptySlots(): Record<SlotAxis, SlotTag[]> {
  return Object.fromEntries(SLOT_AXES.map((a) => [a, []])) as unknown as Record<
    SlotAxis,
    SlotTag[]
  >;
}

// index と入れ替え先が範囲内のときだけ入れ替えた新配列を返す(範囲外は元配列のまま)
function swapped(list: SlotTag[], from: number, to: number): SlotTag[] {
  if (from < 0 || to < 0 || from >= list.length || to >= list.length) {
    return list;
  }
  const next = [...list];
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}

// 編集中のスロット構造(UI 状態)。compose 結果などのサーバー状態は持たない
export const useSlotStore = create<SlotState>((set) => ({
  slots: emptySlots(),
  addTag: (axis, name) =>
    set((s) => {
      // 同一スロット内の重複投入は no-op(重複除去は M2a の compose 側でも行わない前提)
      if (s.slots[axis].some((t) => t.name === name)) {
        return s;
      }
      return { slots: { ...s.slots, [axis]: [...s.slots[axis], { name }] } };
    }),
  removeTag: (axis, name) =>
    set((s) => ({
      slots: { ...s.slots, [axis]: s.slots[axis].filter((t) => t.name !== name) },
    })),
  moveUp: (axis, index) =>
    set((s) => ({ slots: { ...s.slots, [axis]: swapped(s.slots[axis], index, index - 1) } })),
  moveDown: (axis, index) =>
    set((s) => ({ slots: { ...s.slots, [axis]: swapped(s.slots[axis], index, index + 1) } })),
  modelId: null,
  setModel: (id) => set({ modelId: id }),
  // 1.0 は「重みなし」と同義のため undefined に丸める(直列化の素通しと表示の一貫性)
  setWeight: (axis, name, weight) =>
    set((s) => {
      const w = weight !== undefined && Math.abs(weight - 1) < 1e-9 ? undefined : weight;
      return {
        slots: {
          ...s.slots,
          [axis]: s.slots[axis].map((t) => (t.name === name ? { ...t, weight: w } : t)),
        },
      };
    }),
  replaceSlot: (axis, tags) => set((s) => ({ slots: { ...s.slots, [axis]: tags } })),
}));
