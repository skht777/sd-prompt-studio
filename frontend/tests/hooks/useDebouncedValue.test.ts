import { act, renderHook } from "@testing-library/react";
import { useDebouncedValue } from "../../src/hooks/useDebouncedValue";

describe("useDebouncedValue", () => {
  it("遅延時間が経過するまで値を更新しない", () => {
    vi.useFakeTimers();
    const { result, rerender } = renderHook(({ v }) => useDebouncedValue(v, 300), {
      initialProps: { v: "a" },
    });

    rerender({ v: "ab" });
    expect(result.current).toBe("a");

    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(result.current).toBe("ab");
    vi.useRealTimers();
  });
});
