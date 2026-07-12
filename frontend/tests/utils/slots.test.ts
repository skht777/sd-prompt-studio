import { describe, expect, it } from "vitest";
import { emptySlots } from "../../src/stores/slotStore";
import { toRecipeSlots } from "../../src/utils/slots";

describe("toRecipeSlots", () => {
  it("空スロットを落としてタグ配列を素通しする", () => {
    const slots = emptySlots();
    slots.attire = [{ name: "school uniform", weight: 0.8 }];
    const result = toRecipeSlots(slots);
    expect(result).toEqual({ attire: [{ name: "school uniform", weight: 0.8 }] });
    expect(result.expression).toBeUndefined();
  });

  it("全スロット空なら空オブジェクトを返す", () => {
    expect(toRecipeSlots(emptySlots())).toEqual({});
  });
});
