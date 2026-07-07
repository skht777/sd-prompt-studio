import { useEffect, useState } from "react";

// 値の変更が delayMs 落ち着くまで反映を遅らせる(検索入力のAPI呼び出し抑制)
export function useDebouncedValue<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delayMs);
    return () => clearTimeout(timer);
  }, [value, delayMs]);
  return debounced;
}
