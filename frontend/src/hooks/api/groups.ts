import { queryOptions } from "@tanstack/react-query";
import type { AxisFilter, TagGroupNode, TagHit } from "../../types/catalog";

async function fetchGroups(axis: AxisFilter | null): Promise<TagGroupNode[]> {
  const qs = axis ? `?axis=${encodeURIComponent(axis)}` : "";
  const res = await fetch(`/api/groups${qs}`);
  if (!res.ok) {
    throw new Error(`groups fetch failed: ${res.status}`);
  }
  return (await res.json()) as TagGroupNode[];
}

async function fetchGroupTags(slug: string): Promise<TagHit[]> {
  const res = await fetch(`/api/groups/${encodeURIComponent(slug)}/tags`);
  if (!res.ok) {
    throw new Error(`group tags fetch failed: ${res.status}`);
  }
  return (await res.json()) as TagHit[];
}

// カタログは静的データのためセッション中は再取得しない
export function groupsOptions(axis: AxisFilter | null) {
  return queryOptions({
    queryKey: ["groups", axis],
    queryFn: () => fetchGroups(axis),
    staleTime: Infinity,
  });
}

export function groupTagsOptions(slug: string) {
  return queryOptions({
    queryKey: ["groups", "tags", slug],
    queryFn: () => fetchGroupTags(slug),
    staleTime: Infinity,
  });
}
