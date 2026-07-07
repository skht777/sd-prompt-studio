import { queryOptions } from "@tanstack/react-query";
import type { AxisFilter, TagHit } from "../../types/catalog";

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
