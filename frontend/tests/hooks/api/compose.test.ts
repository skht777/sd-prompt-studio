import { describe, expect, it } from "vitest";
import { composeOptions, toComposePayload } from "../../../src/hooks/api/compose";
import { emptySlots } from "../../../src/stores/slotStore";

describe("toComposePayload", () => {
  it("空スロットを落としてタグ名の配列にする", () => {
    const slots = emptySlots();
    slots.expression = [{ name: "smile" }];
    slots.attire = [{ name: "school uniform" }, { name: "pleated skirt" }];
    expect(toComposePayload(slots)).toEqual({
      expression: ["smile"],
      attire: ["school uniform", "pleated skirt"],
    });
  });

  it("全スロットが空なら空オブジェクトを返す", () => {
    expect(toComposePayload(emptySlots())).toEqual({});
  });
});

describe("composeOptions", () => {
  it("payloadが空のときはクエリを無効化する", () => {
    expect(composeOptions({}).enabled).toBe(false);
    expect(composeOptions({ expression: ["smile"] }).enabled).toBe(true);
  });
});
