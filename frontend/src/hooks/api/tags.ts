import { queryOptions } from "@tanstack/react-query";
import type { AxisFilter, TagDetail, TagHit } from "../../types/catalog";

async function fetchTagSearch(q: string, axis: AxisFilter | null): Promise<TagHit[]> {
  const params = new URLSearchParams({ q });
  if (axis) {
    params.set("axis", axis);
  }
  const res = await fetch(`/api/tags/search?${params.toString()}`);
  if (!res.ok) {
    throw new Error(`tag search failed: ${res.status}`);
  }
  return (await res.json()) as TagHit[];
}

export function tagSearchOptions(q: string, axis: AxisFilter | null) {
  return queryOptions({
    queryKey: ["tags", "search", q, axis],
    queryFn: () => fetchTagSearch(q, axis),
    enabled: q.trim().length > 0,
    staleTime: 60_000,
  });
}

async function fetchTagDetail(name: string): Promise<TagDetail> {
  const res = await fetch(`/api/tags/${encodeURIComponent(name)}`);
  if (!res.ok) {
    throw new Error(`tag detail failed: ${res.status}`);
  }
  return (await res.json()) as TagDetail;
}

export function tagDetailOptions(name: string) {
  return queryOptions({
    queryKey: ["tags", "detail", name],
    queryFn: () => fetchTagDetail(name),
    staleTime: Infinity,
    // 404(カタログ未収載)にリトライしても無駄なため即座にエラー確定させる
    retry: false,
  });
}
