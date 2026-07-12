import { describe, expect, it } from "vitest";
import { deriveStarterMode } from "../../../src/components/starter/starterMode";
import { emptySlots } from "../../../src/stores/slotStore";

function slotsWith(axes: Record<string, string[]>) {
  const slots = emptySlots();
  for (const [axis, names] of Object.entries(axes)) {
    // @ts-expect-error テスト用の動的キー代入
    slots[axis] = names.map((name) => ({ name }));
  }
  return slots;
}

describe("deriveStarterMode", () => {
  it("空ボードでは大パネルを出す", () => {
    expect(deriveStarterMode(emptySlots(), false, false)).toBe("panel");
  });

  it("空ボードでも手動で畳まれていれば縮退バーになる", () => {
    expect(deriveStarterMode(emptySlots(), true, false)).toBe("bar");
  });

  it("タグが1つでも入れば縮退バーになる", () => {
    expect(deriveStarterMode(slotsWith({ character: ["hatsune miku"] }), false, false)).toBe("bar");
  });

  it("非空ボードでも手動展開されていればパネルを出す", () => {
    expect(deriveStarterMode(slotsWith({ character: ["hatsune miku"] }), false, true)).toBe(
      "panel",
    );
  });

  it("対象6軸がすべて埋まったら非表示になる", () => {
    const slots = slotsWith({
      subject: ["1girl"],
      expression: ["smile"],
      activity: ["sitting"],
      framing: ["upper body"],
      location: ["classroom"],
      time_weather: ["night"],
    });
    expect(deriveStarterMode(slots, false, true)).toBe("hidden");
  });
});
