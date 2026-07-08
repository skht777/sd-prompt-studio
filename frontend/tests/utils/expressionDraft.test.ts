// deriveTags: プリセット→パーツ→追加分の順で合成し重複除去
// toSlotTags: strength 1.0 相当は weight なし、0.8 は全タグに weight
// draftFromSlot: 既存タグは extras として読み込み、全タグ同一 weight なら strength 復元
// linkSuggestions: trigger 一致かつ未収録のみ、重複提案は 1 回
// guardMessages: 上限超過と破綻ペアの両方
import { describe, expect, it } from "vitest";
import {
  deriveTags,
  draftFromSlot,
  emptyDraft,
  guardMessages,
  linkSuggestions,
  toSlotTags,
} from "../../src/utils/expressionDraft";
import type { ExpressionSeeds } from "../../src/types/expressions";

const SEEDS: ExpressionSeeds = {
  presets: [
    {
      id: "joy",
      emotion: "喜",
      label: "喜び",
      intensity: 2,
      tags: ["smile", "happy", "open mouth", "sparkling eyes"],
    },
  ],
  groups: [
    { id: "eyes", label: "目", tags: ["sparkling eyes", "wide-eyed", "closed eyes"] },
    { id: "mouth-corner", label: "口角", tags: ["smile", "frown"] },
    { id: "mouth-open", label: "口の開閉", tags: ["open mouth", "parted lips"] },
    { id: "cheeks", label: "頬", tags: ["blush"] },
  ],
  links: [{ trigger: "smile", tags: ["tareme", "blush"], reason: "目・頬の連動" }],
  guards: { max_tags: 5, incoherent_pairs: [["wide-eyed", "open mouth"]] },
};

describe("expressionDraft", () => {
  it("deriveTagsはパーツ選択でグループ内のプリセットタグを置換する", () => {
    // mouth-open=parted lips → open mouth が置換され smile(口角)は残る。
    // eyes=null(なし)→ sparkling eyes が外れる。extras は末尾に加算
    const draft = {
      ...emptyDraft(),
      presetId: "joy",
      parts: { "mouth-open": "parted lips", eyes: null },
      extras: ["tears"],
    };
    expect(deriveTags(draft, SEEDS)).toEqual(["smile", "happy", "parted lips", "tears"]);
  });

  it("deriveTagsはパーツ未選択ならプリセットをそのまま使い重複を除く", () => {
    const draft = { ...emptyDraft(), presetId: "joy", extras: ["smile", "blush"] };
    expect(deriveTags(draft, SEEDS)).toEqual([
      "smile",
      "happy",
      "open mouth",
      "sparkling eyes",
      "blush",
    ]);
  });

  it("toSlotTagsはstrengthを全タグへ適用し1.0相当は素通し", () => {
    const draft = { ...emptyDraft(), extras: ["smile", "blush"], strength: 0.8 };
    expect(toSlotTags(draft, SEEDS)).toEqual([
      { name: "smile", weight: 0.8 },
      { name: "blush", weight: 0.8 },
    ]);
    const plain = { ...emptyDraft(), extras: ["smile"], strength: 1 };
    expect(toSlotTags(plain, SEEDS)).toEqual([{ name: "smile" }]);
  });

  it("draftFromSlotは既存タグをextrasに読み込み同一weightならstrengthを復元する", () => {
    const draft = draftFromSlot([
      { name: "smile", weight: 0.7 },
      { name: "blush", weight: 0.7 },
    ]);
    expect(draft.extras).toEqual(["smile", "blush"]);
    expect(draft.strength).toBe(0.7);
    const mixed = draftFromSlot([{ name: "smile", weight: 0.7 }, { name: "blush" }]);
    expect(mixed.strength).toBe(1);
  });

  it("linkSuggestionsはtrigger一致かつ未収録のタグだけを提案する", () => {
    expect(linkSuggestions(["smile", "blush"], SEEDS.links)).toEqual([
      { tag: "tareme", reason: "目・頬の連動" },
    ]);
    expect(linkSuggestions(["frown"], SEEDS.links)).toEqual([]);
  });

  it("guardMessagesは上限超過と破綻ペアを両方返す", () => {
    const tags = ["a", "b", "c", "d", "e", "wide-eyed", "open mouth"];
    const messages = guardMessages(tags, SEEDS.guards);
    expect(messages.some((m) => m.includes("5"))).toBe(true);
    expect(messages.some((m) => m.includes("wide-eyed"))).toBe(true);
    expect(guardMessages(["smile"], SEEDS.guards)).toEqual([]);
  });
});
