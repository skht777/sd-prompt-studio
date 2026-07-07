import { describe, expect, it } from "vitest";
import { routeTag } from "../../src/utils/slotRouting";

describe("routeTag", () => {
  it("キャラ(4)と作品(3)はcharacterへ振り分ける", () => {
    expect(routeTag({ axis: null, category: 4 })).toBe("character");
    expect(routeTag({ axis: null, category: 3 })).toBe("character");
  });

  it("アーティスト(1)はstyleへ振り分ける", () => {
    expect(routeTag({ axis: null, category: 1 })).toBe("style");
  });

  it("コンテンツ軸は同名スロットへ振り分ける", () => {
    expect(routeTag({ axis: "attire", category: 0 })).toBe("attire");
    expect(routeTag({ axis: "time_weather", category: 0 })).toBe("time_weather");
  });

  it("other_contentはotherへ読み替える", () => {
    expect(routeTag({ axis: "other_content", category: 0 })).toBe("other");
  });

  it("軸未分類はotherへ落とす", () => {
    expect(routeTag({ axis: null, category: 0 })).toBe("other");
    expect(routeTag({ axis: null, category: 5 })).toBe("other");
  });
});
