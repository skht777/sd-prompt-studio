import { describe, expect, it } from "vitest";
import { routeTag } from "../../src/utils/slotRouting";

describe("routeTag", () => {
  it("キャラ(4)と作品(3)はcharacterへ振り分ける", () => {
    expect(routeTag({ name: "x", axis: null, category: 4 })).toBe("character");
    expect(routeTag({ name: "x", axis: null, category: 3 })).toBe("character");
  });

  it("アーティスト(1)はstyleへ振り分ける", () => {
    expect(routeTag({ name: "x", axis: null, category: 1 })).toBe("style");
  });

  it("コンテンツ軸は同名スロットへ振り分ける", () => {
    expect(routeTag({ name: "x", axis: "attire", category: 0 })).toBe("attire");
    expect(routeTag({ name: "x", axis: "time_weather", category: 0 })).toBe("time_weather");
  });

  it("other_contentはotherへ読み替える", () => {
    expect(routeTag({ name: "x", axis: "other_content", category: 0 })).toBe("other");
  });

  it("軸未分類はotherへ落とす", () => {
    expect(routeTag({ name: "x", axis: null, category: 0 })).toBe("other");
    expect(routeTag({ name: "x", axis: null, category: 5 })).toBe("other");
  });

  const SEEDS = { subject: ["1girl", "solo"], rating: ["general", "explicit"] };

  it("静的シード語彙はsubject/ratingへ振り分ける", () => {
    expect(routeTag({ name: "1girl", axis: null, category: 0 }, SEEDS)).toBe("subject");
    expect(routeTag({ name: "general", axis: null, category: 0 }, SEEDS)).toBe("rating");
  });

  it("シード未指定なら従来の規則で振り分ける", () => {
    expect(routeTag({ name: "1girl", axis: null, category: 0 })).toBe("other");
  });
});
