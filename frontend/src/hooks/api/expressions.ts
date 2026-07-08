import { queryOptions } from "@tanstack/react-query";
import type { ExpressionSeeds } from "../../types/expressions";

export function expressionSeedsOptions() {
  return queryOptions({
    queryKey: ["seeds", "expressions"],
    queryFn: async (): Promise<ExpressionSeeds> => {
      const res = await fetch("/api/seeds/expressions");
      if (!res.ok) {
        throw new Error(`expression seeds failed: ${res.status}`);
      }
      return (await res.json()) as ExpressionSeeds;
    },
    staleTime: Infinity,
  });
}
