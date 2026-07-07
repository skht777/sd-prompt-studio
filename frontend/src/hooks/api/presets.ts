import { queryOptions } from "@tanstack/react-query";
import type { ModelPreset, SlotSeeds } from "../../types/presets";

async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`fetch failed: ${url}: ${res.status}`);
  }
  return (await res.json()) as T;
}

// プリセットと静的シードは起動中に変化しないため staleTime: Infinity
export function modelPresetsOptions() {
  return queryOptions({
    queryKey: ["presets", "models"],
    queryFn: () => fetchJson<ModelPreset[]>("/api/presets/models"),
    staleTime: Infinity,
  });
}

export function slotSeedsOptions() {
  return queryOptions({
    queryKey: ["seeds", "slots"],
    queryFn: () => fetchJson<SlotSeeds>("/api/seeds/slots"),
    staleTime: Infinity,
  });
}
