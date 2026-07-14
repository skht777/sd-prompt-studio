import { queryOptions } from "@tanstack/react-query";

import type { Template } from "../../types/templates";

async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`GET ${url} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}

// 同梱テンプレート一覧(静的 seeds 由来のため無期限キャッシュ)
export function templatesOptions() {
  return queryOptions({
    queryKey: ["templates"],
    queryFn: () => fetchJson<Template[]>("/api/templates"),
    staleTime: Infinity,
  });
}
