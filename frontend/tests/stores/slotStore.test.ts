import { beforeEach, describe, expect, it } from "vitest";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

describe("slotStore", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots() });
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
});
