import { queryOptions } from "@tanstack/react-query";
import type { Recipe, RecipeInput, RecipeSummary } from "../../types/recipes";

async function jsonOrThrow<T>(res: Response, context: string): Promise<T> {
  if (!res.ok) {
    throw new Error(`${context} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}

const JSON_HEADERS = { "Content-Type": "application/json" };

export function recipesListOptions() {
  return queryOptions({
    queryKey: ["recipes"],
    queryFn: async () => jsonOrThrow<RecipeSummary[]>(await fetch("/api/recipes"), "recipes list"),
  });
}

export async function fetchRecipe(id: number): Promise<Recipe> {
  return jsonOrThrow(await fetch(`/api/recipes/${id}`), "recipe get");
}

export async function createRecipe(input: RecipeInput): Promise<Recipe> {
  return jsonOrThrow(
    await fetch("/api/recipes", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "recipe create",
  );
}

export async function updateRecipe(id: number, input: RecipeInput): Promise<Recipe> {
  return jsonOrThrow(
    await fetch(`/api/recipes/${id}`, {
      method: "PUT",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    }),
    "recipe update",
  );
}

export async function duplicateRecipe(id: number): Promise<Recipe> {
  return jsonOrThrow(
    await fetch(`/api/recipes/${id}/duplicate`, { method: "POST" }),
    "recipe duplicate",
  );
}

export async function deleteRecipe(id: number): Promise<void> {
  const res = await fetch(`/api/recipes/${id}`, { method: "DELETE" });
  if (!res.ok) {
    throw new Error(`recipe delete failed: ${res.status}`);
  }
}
