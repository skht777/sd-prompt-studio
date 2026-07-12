import { describe, expect, it } from "vitest";
import { suggestOptions } from "../../../src/hooks/api/suggest";
import { SUGGEST_AXES, SUGGEST_INPUT_AXES, isSuggestAxis } from "../../../src/types/suggest";

describe("suggest types/options", () => {
  it("SUGGEST_AXESはコンテンツ9軸でsubjectとratingを含まない", () => {
    expect(SUGGEST_AXES).toHaveLength(9);
    expect(SUGGEST_AXES).not.toContain("subject");
    expect(SUGGEST_AXES).not.toContain("rating");
    expect(SUGGEST_AXES).not.toContain("style");
    expect(isSuggestAxis("attire")).toBe(true);
    expect(isSuggestAxis("character")).toBe(false);
  });

  it("入力軸はsubject+9軸", () => {
    expect(SUGGEST_INPUT_AXES).toHaveLength(10);
    expect(SUGGEST_INPUT_AXES[0]).toBe("subject");
  });

  it("入力タグが空ならクエリは無効", () => {
    expect(suggestOptions([], "attire").enabled).toBe(false);
    expect(suggestOptions(["1girl"], "attire").enabled).toBe(true);
  });

  it("queryKeyは軸とタグ列とlimitで安定する", () => {
    expect(suggestOptions(["a", "b"], "location", 10).queryKey).toEqual([
      "suggest",
      "location",
      ["a", "b"],
      10,
    ]);
  });

  it("タグ順序が違っても同じqueryKeyになる", () => {
    expect(suggestOptions(["b", "a"], "location", 10).queryKey).toEqual(
      suggestOptions(["a", "b"], "location", 10).queryKey,
    );
  });
});
