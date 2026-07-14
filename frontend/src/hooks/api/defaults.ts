import { queryOptions } from "@tanstack/react-query";

import type { AxisDefaults } from "../../types/defaults";
import { fetchJson } from "./fetchJson";

// 軸別定番辞書(静的 seeds 由来のため無期限キャッシュ)
export function defaultsOptions() {
  return queryOptions({
    queryKey: ["defaults"],
    queryFn: () => fetchJson<AxisDefaults[]>("/api/defaults"),
    staleTime: Infinity,
  });
}
