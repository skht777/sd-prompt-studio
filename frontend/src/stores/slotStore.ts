import { create } from "zustand";
import type { LoraRef } from "../types/loras";
import { STARTER_AXES } from "../types/starters";
import type { StarterAxis } from "../types/starters";
import { SLOT_AXES, isSlotAxis } from "../types/slots";
import type { SlotAxis, SlotTag } from "../types/slots";
import type { AutoFix, OutputProfile } from "../types/validate";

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
  profile: OutputProfile;
  setProfile: (profile: OutputProfile) => void;
  dismissed: string[];
  dismissWarning: (key: string) => void;
  setSlots: (incoming: Partial<Record<SlotAxis, SlotTag[]>>) => void;
  applyFix: (fix: AutoFix) => void;
  applyStarter: (
    starterSlots: Partial<Record<StarterAxis, string[]>>,
  ) => { axis: SlotAxis; name: string }[];
  loras: LoraRef[];
  setLoras: (loras: LoraRef[]) => void;
  recipeId: number | null;
  recipeName: string | null;
  recipeMemo: string;
  savedSnapshot: string | null;
  markSaved: (id: number, name: string, memo: string) => void;
  resetRecipeMeta: () => void;
}

// dirty 判定用スナップショット(保存対象 = モデル+スロット+LoRA。profile 等の UI 状態は含めない)
export function recipeSnapshot(
  modelId: string | null,
  slots: Record<SlotAxis, SlotTag[]>,
  loras: LoraRef[],
): string {
  return JSON.stringify({ modelId, slots, loras });
}

// 1.0 は「重みなし」と同義のため undefined に丸める(直列化の素通しと表示の一貫性)
function normalizeWeight(weight: number | undefined): number | undefined {
  return weight !== undefined && Math.abs(weight - 1) < 1e-9 ? undefined : weight;
}

function normalizeTags(tags: SlotTag[]): SlotTag[] {
  return tags.map((t) => {
    const w = normalizeWeight(t.weight);
    return w === undefined ? { name: t.name } : { name: t.name, weight: w };
  });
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
      // 同一スロット内の重複投入は no-op(スロット横断の重複除去は compose 側が行う)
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
      const w = normalizeWeight(weight);
      return {
        slots: {
          ...s.slots,
          [axis]: s.slots[axis].map((t) => (t.name === name ? { ...t, weight: w } : t)),
        },
      };
    }),
  replaceSlot: (axis, tags) => set((s) => ({ slots: { ...s.slots, [axis]: normalizeTags(tags) } })),
  profile: "a1111",
  // profile 切替で warning の severity が変わり得るため、無視状態はリセットする
  setProfile: (profile) => set({ profile, dismissed: [] }),
  dismissed: [],
  dismissWarning: (key) => set((s) => ({ dismissed: [...s.dismissed, key] })),
  // decompose / レシピ読込の一括反映。未指定の軸は空へ戻す(全置換)
  setSlots: (incoming) =>
    set(() => {
      const next = emptySlots();
      for (const [axis, tags] of Object.entries(incoming)) {
        if (isSlotAxis(axis) && tags !== undefined) {
          next[axis] = normalizeTags(tags);
        }
      }
      return { slots: next };
    }),
  // 警告のワンクリック修正(M2 設計 §6)。targets.tag はスロット上の表記と一致する契約
  applyFix: (fix) =>
    set((s) => {
      const slots = { ...s.slots };
      if (fix.action === "remove_tags") {
        for (const t of fix.targets) {
          if (isSlotAxis(t.axis)) {
            slots[t.axis] = slots[t.axis].filter((tag) => tag.name !== t.tag);
          }
        }
      } else {
        const { axis, tag } = fix.target;
        if (isSlotAxis(axis)) {
          const w = normalizeWeight(fix.to.weight);
          // 置換先が同一軸に既存なら対象タグの削除のみ(同名チップの重複を防ぐ)
          const exists = slots[axis].some((t) => t.name === fix.to.name && t.name !== tag);
          slots[axis] = exists
            ? slots[axis].filter((t) => t.name !== tag)
            : slots[axis].map((t) =>
                t.name === tag
                  ? w === undefined
                    ? { name: fix.to.name }
                    : { name: fix.to.name, weight: w }
                  : t,
              );
        }
      }
      return { slots };
    }),
  // シーンの種を適用する(starters spec §2.2)
  // - 空いている軸のみ埋める(既にタグがある軸はスキップ — キャラ断片との合成を壊さない)
  // - 追加した (axis, name) の配列を返す。Undo はこれを removeTag で逆再生する
  applyStarter: (starterSlots) => {
    const added: { axis: SlotAxis; name: string }[] = [];
    set((s) => {
      const next = { ...s.slots };
      for (const axis of STARTER_AXES) {
        const names = starterSlots[axis];
        const canFill = names !== undefined && names.length > 0 && next[axis].length === 0;
        if (canFill) {
          next[axis] = names.map((name) => ({ name }));
          added.push(...names.map((name) => ({ axis: axis as SlotAxis, name })));
        }
      }
      return added.length > 0 ? { slots: next } : s;
    });
    return added;
  },
  loras: [],
  setLoras: (loras) => set({ loras }),
  recipeId: null,
  recipeName: null,
  // 開いているレシピの memo(保存モーダルの初期値。上書き保存で memo を消さないための保持)
  recipeMemo: "",
  savedSnapshot: null,
  markSaved: (id, name, memo) =>
    set((s) => ({
      recipeId: id,
      recipeName: name,
      recipeMemo: memo,
      savedSnapshot: recipeSnapshot(s.modelId, s.slots, s.loras),
    })),
  // インポート取り込みは「別のプロンプトを取り込む」操作のため、開いていたレシピへの
  // 上書き事故を防ぐ目的でレシピメタを新規扱いにリセットする
  resetRecipeMeta: () =>
    set({ recipeId: null, recipeName: null, recipeMemo: "", savedSnapshot: null }),
}));
