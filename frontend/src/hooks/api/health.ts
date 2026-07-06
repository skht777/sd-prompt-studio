import { queryOptions } from "@tanstack/react-query";

interface Health {
  status: string;
  version: string;
}

async function fetchHealth(): Promise<Health> {
  const res = await fetch("/api/health");
  if (!res.ok) {
    throw new Error(`health check failed: ${res.status}`);
  }
  return (await res.json()) as Health;
}

export function healthQueryOptions() {
  return queryOptions({
    queryKey: ["health"],
    queryFn: fetchHealth,
    retry: false,
  });
}
