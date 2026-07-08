import { queryOptions } from "@tanstack/react-query";
import type { Lora, LoraInput } from "../../types/loras";

async function jsonOrThrow<T>(res: Response, context: string): Promise<T> {
  if (!res.ok) {
    throw new Error(`${context} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}

const JSON_HEADERS = { "Content-Type": "application/json" };

export function lorasListOptions() {
  return queryOptions({
    queryKey: ["loras"],
    queryFn: async () => jsonOrThrow<Lora[]>(await fetch("/api/loras"), "loras list"),
  });
}

export async function createLora(input: LoraInput): Promise<Lora> {
  return jsonOrThrow(
    await fetch("/api/loras", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "lora create",
  );
}

export async function updateLora(id: number, input: LoraInput): Promise<Lora> {
  return jsonOrThrow(
    await fetch(`/api/loras/${id}`, {
      method: "PUT",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "lora update",
  );
}

export async function deleteLora(id: number): Promise<void> {
  const res = await fetch(`/api/loras/${id}`, { method: "DELETE" });
  if (!res.ok) {
    throw new Error(`lora delete failed: ${res.status}`);
  }
}
