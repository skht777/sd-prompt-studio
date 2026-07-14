import { queryOptions } from "@tanstack/react-query";
import type { Starter } from "../../types/starters";
import { fetchJson } from "./fetchJson";

// 種は起動中に変化しない静的データのため staleTime: Infinity
export function startersOptions() {
  return queryOptions({
    queryKey: ["starters"],
    queryFn: () => fetchJson<Starter[]>("/api/starters"),
    staleTime: Infinity,
  });
}
