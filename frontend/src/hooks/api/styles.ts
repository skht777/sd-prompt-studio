import { queryOptions } from "@tanstack/react-query";
import type { StyleSeeds } from "../../types/styles";

export function styleSeedsOptions() {
  return queryOptions({
    queryKey: ["seeds", "styles"],
    queryFn: async (): Promise<StyleSeeds> => {
      const res = await fetch("/api/seeds/styles");
      if (!res.ok) {
        throw new Error(`style seeds failed: ${res.status}`);
      }
      return (await res.json()) as StyleSeeds;
    },
    staleTime: Infinity,
  });
}
