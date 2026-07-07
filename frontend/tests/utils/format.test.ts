import { formatPostCount } from "../../src/utils/format";

const TEST_MILLION = 2.898e6;
const TEST_THOUSAND = 1.234e3;

describe("formatPostCount", () => {
  it("100万以上はM表記にする", () => {
    expect(formatPostCount(Math.round(TEST_MILLION))).toBe("2.9M");
  });
  it("1000以上はK表記にする", () => {
    expect(formatPostCount(Math.round(TEST_THOUSAND))).toBe("1.2K");
  });
  it("1000未満はそのまま", () => {
    expect(formatPostCount(999)).toBe("999");
  });
});
