import { queryOptions } from "@tanstack/react-query";
import type { Starter } from "../../types/starters";

async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`fetch failed: ${url}: ${res.status}`);
  }
  return (await res.json()) as T;
}

// 種は起動中に変化しない静的データのため staleTime: Infinity
export function startersOptions() {
  return queryOptions({
    queryKey: ["starters"],
    queryFn: () => fetchJson<Starter[]>("/api/starters"),
    staleTime: Infinity,
  });
}
