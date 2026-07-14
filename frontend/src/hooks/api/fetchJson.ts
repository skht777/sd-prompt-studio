// GET 専用の共通フェッチヘルパ。静的 seeds 由来の一覧取得(starters/defaults/templates 等)で
// 重複していた実装を集約する。POST 等ボディ付きリクエストは recipes.ts の jsonOrThrow を使う
export async function fetchJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`GET ${url} failed: ${res.status}`);
  }
  return (await res.json()) as T;
}
