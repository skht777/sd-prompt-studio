import { queryOptions } from "@tanstack/react-query";

import type { AxisDefaults } from "../../types/defaults";

async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`GET ${url} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}

// 軸別定番辞書(静的 seeds 由来のため無期限キャッシュ)
export function defaultsOptions() {
  return queryOptions({
    queryKey: ["defaults"],
    queryFn: () => fetchJson<AxisDefaults[]>("/api/defaults"),
    staleTime: Infinity,
  });
}
