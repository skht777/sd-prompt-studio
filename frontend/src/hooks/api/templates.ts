import { queryOptions } from "@tanstack/react-query";

import type { Template } from "../../types/templates";
import { fetchJson } from "./fetchJson";

// 同梱テンプレート一覧(静的 seeds 由来のため無期限キャッシュ)
export function templatesOptions() {
  return queryOptions({
    queryKey: ["templates"],
    queryFn: () => fetchJson<Template[]>("/api/templates"),
    staleTime: Infinity,
  });
}
