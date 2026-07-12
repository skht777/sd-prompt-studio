import { beforeEach, describe, expect, it } from "vitest";
import { emptySlots, recipeSnapshot, useSlotStore } from "../../src/stores/slotStore";

describe("slotStore", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: null,
      profile: "a1111",
      dismissed: [],
      loras: [],
      recipeId: null,
      recipeName: null,
      savedSnapshot: null,
    });
  });

  it("タグを末尾に追加する", () => {
    useSlotStore.getState().addTag("attire", "school uniform");
    useSlotStore.getState().addTag("attire", "pleated skirt");
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual([
      "school uniform",
      "pleated skirt",
    ]);
  });

  it("同一スロットへの重複追加はno-op", () => {
    useSlotStore.getState().addTag("attire", "school uniform");
    useSlotStore.getState().addTag("attire", "school uniform");
    expect(useSlotStore.getState().slots.attire).toHaveLength(1);
  });

  it("タグを削除できる", () => {
    useSlotStore.getState().addTag("attire", "school uniform");
    useSlotStore.getState().removeTag("attire", "school uniform");
    expect(useSlotStore.getState().slots.attire).toHaveLength(0);
  });

  it("moveUpで1つ前と入れ替える", () => {
    useSlotStore.getState().addTag("attire", "a");
    useSlotStore.getState().addTag("attire", "b");
    useSlotStore.getState().moveUp("attire", 1);
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual(["b", "a"]);
  });

  it("先頭のmoveUpと末尾のmoveDownはno-op", () => {
    useSlotStore.getState().addTag("attire", "a");
    useSlotStore.getState().addTag("attire", "b");
    useSlotStore.getState().moveUp("attire", 0);
    useSlotStore.getState().moveDown("attire", 1);
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual(["a", "b"]);
  });

  it("setWeightで重みを設定し1.0はundefinedに丸める", () => {
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().setWeight("expression", "smile", 0.8);
    expect(useSlotStore.getState().slots.expression[0].weight).toBe(0.8);
    useSlotStore.getState().setWeight("expression", "smile", 1);
    expect(useSlotStore.getState().slots.expression[0].weight).toBeUndefined();
  });

  it("setModelで選択プリセットを保持する", () => {
    useSlotStore.getState().setModel("noobai-xl-vpred");
    expect(useSlotStore.getState().modelId).toBe("noobai-xl-vpred");
  });

  it("replaceSlotでスロットを丸ごと差し替える", () => {
    useSlotStore.getState().addTag("rating", "general");
    useSlotStore.getState().replaceSlot("rating", [{ name: "explicit" }]);
    expect(useSlotStore.getState().slots.rating.map((t) => t.name)).toEqual(["explicit"]);
  });

  it("setSlotsは全軸を置換し未指定軸を空にする", () => {
    useSlotStore.getState().addTag("attire", "old tag");
    useSlotStore.getState().setSlots({ expression: [{ name: "smile", weight: 0.8 }] });
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    expect(useSlotStore.getState().slots.attire).toEqual([]);
  });

  it("setSlotsはweight1.0をundefinedに正規化する", () => {
    // 1 は「weight 1.0 相当(重みなし)」を表す
    useSlotStore.getState().setSlots({ expression: [{ name: "smile", weight: 1 }] });
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile" }]);
  });

  it("replaceSlotもweight1.0をundefinedに正規化する", () => {
    // 1 は「weight 1.0 相当(重みなし)」を表す
    useSlotStore.getState().replaceSlot("expression", [{ name: "smile", weight: 1 }]);
    expect(useSlotStore.getState().slots.expression).toEqual([{ name: "smile" }]);
  });

  it("applyFixのremove_tagsは対象タグを削除する", () => {
    useSlotStore.getState().addTag("style", "score_9");
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().applyFix({
      action: "remove_tags",
      targets: [{ axis: "style", tag: "score_9" }],
    });
    expect(useSlotStore.getState().slots.style).toEqual([]);
    expect(useSlotStore.getState().slots.expression).toHaveLength(1);
  });

  it("applyFixのreplace_tagはタグを置換し重みを引き継ぐ", () => {
    useSlotStore.getState().addTag("subject", "without humans");
    useSlotStore.getState().applyFix({
      action: "replace_tag",
      target: { axis: "subject", tag: "without humans" },
      to: { name: "no humans", weight: 0.8 },
    });
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans", weight: 0.8 }]);
  });

  it("applyFixのreplace_tagは置換先が既存なら削除のみで重複を作らない", () => {
    useSlotStore.getState().addTag("subject", "no humans");
    useSlotStore.getState().addTag("subject", "without humans");
    useSlotStore.getState().applyFix({
      action: "replace_tag",
      target: { axis: "subject", tag: "without humans" },
      to: { name: "no humans" },
    });
    expect(useSlotStore.getState().slots.subject).toEqual([{ name: "no humans" }]);
  });

  it("applyFixは未知のaxisを無視する", () => {
    useSlotStore.getState().applyFix({
      action: "remove_tags",
      targets: [{ axis: "bogus", tag: "x" }],
    });
    // 例外にならず何も変わらない
    expect(useSlotStore.getState().slots.other).toEqual([]);
  });

  it("dismissWarningはキーを蓄積しprofileの初期値はa1111", () => {
    expect(useSlotStore.getState().profile).toBe("a1111");
    useSlotStore.getState().dismissWarning("unknown-tag|style:foo");
    expect(useSlotStore.getState().dismissed).toContain("unknown-tag|style:foo");
  });

  it("profileの切替はdismissedをリセットする", () => {
    useSlotStore.getState().dismissWarning("unknown-tag|style:foo");
    // severity が profile で変わり得るため、切替時に無視状態をリセットする
    useSlotStore.getState().setProfile("truncate");
    expect(useSlotStore.getState().profile).toBe("truncate");
    expect(useSlotStore.getState().dismissed).toEqual([]);
  });

  it("markSavedでレシピメタとスナップショットが記録されdirtyが解消する", () => {
    useSlotStore.setState({ modelId: "noobai-xl-vpred" });
    useSlotStore.getState().addTag("expression", "smile");
    const s1 = useSlotStore.getState();
    expect(recipeSnapshot(s1.modelId, s1.slots, s1.loras)).not.toBe(s1.savedSnapshot);

    useSlotStore.getState().markSaved(1, "学園もの", "大事なメモ");
    const s2 = useSlotStore.getState();
    expect(s2.recipeId).toBe(1);
    expect(s2.recipeName).toBe("学園もの");
    expect(s2.recipeMemo).toBe("大事なメモ");
    expect(recipeSnapshot(s2.modelId, s2.slots, s2.loras)).toBe(s2.savedSnapshot);

    // 変更すると snapshot と一致しなくなる(= dirty)
    useSlotStore.getState().addTag("expression", "blush");
    const s3 = useSlotStore.getState();
    expect(recipeSnapshot(s3.modelId, s3.slots, s3.loras)).not.toBe(s3.savedSnapshot);
  });

  it("setLorasでLoRA参照列を反映する", () => {
    const loras = [{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }];
    useSlotStore.getState().setLoras(loras);
    expect(useSlotStore.getState().loras).toEqual(loras);
  });

  it("markSaved後にsetLorasするとdirtyになる", () => {
    useSlotStore.setState({ modelId: "noobai-xl-vpred" });
    useSlotStore.getState().markSaved(1, "学園もの", "");
    const s1 = useSlotStore.getState();
    expect(recipeSnapshot(s1.modelId, s1.slots, s1.loras)).toBe(s1.savedSnapshot);

    useSlotStore.getState().setLoras([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
    const s2 = useSlotStore.getState();
    expect(recipeSnapshot(s2.modelId, s2.slots, s2.loras)).not.toBe(s2.savedSnapshot);
  });

  describe("applyStarter", () => {
    it("空いている軸のみ埋めて追加分を返す", () => {
      // character はユーザーが先に置いている(キャラ断片との合成)
      useSlotStore.getState().addTag("subject", "2girls");
      const added = useSlotStore.getState().applyStarter({
        subject: ["1girl", "solo"],
        location: ["classroom"],
        time_weather: ["sunset"],
      });
      const s = useSlotStore.getState();
      // subject は既にタグがあるためスキップされる
      expect(s.slots.subject).toEqual([{ name: "2girls" }]);
      expect(s.slots.location).toEqual([{ name: "classroom" }]);
      expect(s.slots.time_weather).toEqual([{ name: "sunset" }]);
      expect(added).toEqual([
        { axis: "location", name: "classroom" },
        { axis: "time_weather", name: "sunset" },
      ]);
    });

    it("追加分をremoveTagで逆再生すると適用前に戻る", () => {
      const added = useSlotStore.getState().applyStarter({
        subject: ["1girl", "solo"],
        location: ["classroom"],
      });
      for (const { axis, name } of added) {
        useSlotStore.getState().removeTag(axis, name);
      }
      const s = useSlotStore.getState();
      expect(s.slots.subject).toEqual([]);
      expect(s.slots.location).toEqual([]);
    });

    it("全軸が埋まっていれば何も追加せず空配列を返す", () => {
      useSlotStore.getState().addTag("location", "beach");
      const added = useSlotStore.getState().applyStarter({ location: ["classroom"] });
      expect(added).toEqual([]);
      expect(useSlotStore.getState().slots.location).toEqual([{ name: "beach" }]);
    });
  });
});
