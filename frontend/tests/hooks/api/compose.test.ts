import { describe, expect, it } from "vitest";
import { composeOptions, toComposePayload } from "../../../src/hooks/api/compose";
import { emptySlots } from "../../../src/stores/slotStore";

describe("toComposePayload", () => {
  it("空スロットを落としweightは定義時のみ含める", () => {
    const slots = emptySlots();
    slots.expression = [{ name: "smile", weight: 0.8 }];
    slots.attire = [{ name: "school uniform" }];
    expect(toComposePayload(slots)).toEqual({
      expression: [{ name: "smile", weight: 0.8 }],
      attire: [{ name: "school uniform" }],
    });
  });

  it("全スロットが空なら空オブジェクトを返す", () => {
    expect(toComposePayload(emptySlots())).toEqual({});
  });
});

describe("composeOptions", () => {
  it("モデル未選択または空payloadのときはクエリを無効化する", () => {
    expect(composeOptions(null, { expression: [{ name: "smile" }] }).enabled).toBe(false);
    expect(composeOptions("noobai-xl-vpred", {}).enabled).toBe(false);
    expect(composeOptions("noobai-xl-vpred", { expression: [{ name: "smile" }] }).enabled).toBe(
      true,
    );
  });
});
