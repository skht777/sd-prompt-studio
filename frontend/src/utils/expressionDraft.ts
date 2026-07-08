// 表情デザイナーのドラフト合成(純粋ロジック。M3 設計 §4)
// - デザイナー内の状態はモーダルローカル(zustand に置かない)
// - 適用時に toSlotTags で SlotTag[] へ変換し replaceSlot でワンショット反映する
import type { SlotTag } from "../types/slots";
import type { ExpressionGuards, ExpressionLink, ExpressionSeeds } from "../types/expressions";

export interface ExpressionDraft {
  presetId: string | null;
  /** グループ id → 選択タグ(null = 未選択) */
  parts: Record<string, string | null>;
  /** 連動サジェスト採用分・既存スロットからの読み込み分 */
  extras: string[];
  /** 全体強度(全タグに同一 weight。1.0 は素通し) */
  strength: number;
}

export function emptyDraft(): ExpressionDraft {
  return { presetId: null, parts: {}, extras: [], strength: 1 };
}

// 既存の expression スロットを編集継続用に読み込む(プリセット逆引きはしない —
// タグ集合からの復元は多義的なため extras として保持する)。
// weight は全タグ一様のときだけ strength に復元し(範囲検査はしない — スライダー外の値は
// range input 表示上 clamp されるが、未操作なら適用時にそのまま保持される)、
// 非一様の場合は strength=1 とする(適用時に全体強度へ統一される仕様)
export function draftFromSlot(tags: SlotTag[]): ExpressionDraft {
  const weights = tags.map((t) => t.weight);
  const [first] = weights;
  const uniform = tags.length > 0 && first !== undefined && weights.every((w) => w === first);
  return {
    presetId: null,
    parts: {},
    extras: tags.map((t) => t.name),
    strength: uniform && first !== undefined ? first : 1,
  };
}

// プリセット → パーツ選択 → 追加分の順で合成する(先勝ちで重複除去)。
// パーツはグループ内置換: 選択(タグ or なし=null)があるグループのプリセット由来タグを外す
// (モックの「parted lips 選択で open mouth が消える」挙動。M3a レビュー C1)
export function deriveTags(draft: ExpressionDraft, seeds: ExpressionSeeds): string[] {
  const preset = seeds.presets.find((p) => p.id === draft.presetId);
  const touched = new Set(Object.keys(draft.parts));
  const groupOf = new Map<string, string>();
  for (const g of seeds.groups) {
    for (const t of g.tags) {
      groupOf.set(t, g.id);
    }
  }
  const base = (preset?.tags ?? []).filter((t) => {
    const gid = groupOf.get(t);
    return gid === undefined || !touched.has(gid);
  });
  const selected = seeds.groups
    .map((g) => draft.parts[g.id])
    .filter((t): t is string => typeof t === "string");
  return [...new Set([...base, ...selected, ...draft.extras])];
}

export function toSlotTags(draft: ExpressionDraft, seeds: ExpressionSeeds): SlotTag[] {
  const isPlain = Math.abs(draft.strength - 1) < 1e-9;
  return deriveTags(draft, seeds).map((name) =>
    isPlain ? { name } : { name, weight: draft.strength },
  );
}

export function linkSuggestions(
  tags: string[],
  links: ExpressionLink[],
): { tag: string; reason: string }[] {
  const current = new Set(tags);
  const seen = new Set<string>();
  const out: { tag: string; reason: string }[] = [];
  for (const link of links) {
    if (current.has(link.trigger)) {
      for (const tag of link.tags) {
        if (!current.has(tag) && !seen.has(tag)) {
          seen.add(tag);
          out.push({ tag, reason: link.reason });
        }
      }
    }
  }
  return out;
}

// デザイナー内のガードカード(検証エンジンと同じ辞書を API 経由で受ける = 単一ソース)
export function guardMessages(tags: string[], guards: ExpressionGuards): string[] {
  const messages: string[] = [];
  if (tags.length > guards.max_tags) {
    messages.push(
      `表情タグが ${tags.length} 個あります(${guards.max_tags} 個を超えると平均化して逆効果になります)`,
    );
  }
  const current = new Set(tags);
  for (const [a, b] of guards.incoherent_pairs) {
    if (current.has(a) && current.has(b)) {
      messages.push(`「${a}」と「${b}」は破綻しやすい組み合わせです(開目+開口)`);
    }
  }
  return messages;
}
