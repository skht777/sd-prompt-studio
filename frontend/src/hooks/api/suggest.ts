import { queryOptions } from "@tanstack/react-query";
import type { SuggestAxis, SuggestHit } from "../../types/suggest";

async function fetchSuggest(
  tags: string[],
  axis: SuggestAxis,
  limit: number,
): Promise<SuggestHit[]> {
  const params = new URLSearchParams({ tags: tags.join(","), axis, limit: String(limit) });
  const res = await fetch(`/api/suggest?${params.toString()}`);
  if (!res.ok) {
    throw new Error(`suggest failed: ${res.status}`);
  }
  return (await res.json()) as SuggestHit[];
}

// 共起サジェスト(m4-design §2)。入力タグは呼び出し側で debounce 済みを渡す
// タグ順序を正規化(sort)してから queryKey とリクエストの両方に使う。
// suggest API のランキングは入力タグ順に依存しないため、ボード上の並びが違っても
// 同じキャッシュに当たる(振る舞い不変)
export function suggestOptions(tags: string[], axis: SuggestAxis, limit = 10) {
  const sortedTags = tags.toSorted();
  return queryOptions({
    queryKey: ["suggest", axis, sortedTags, limit],
    queryFn: () => fetchSuggest(sortedTags, axis, limit),
    enabled: tags.length > 0,
    staleTime: 30_000,
    // タグ追加の連続操作中に前回候補を保持してちらつきを防ぐ(compose と同方針)。
    // 入力変更直後は旧候補がクリック可能だが、採用はユーザーの明示操作でタグが
    // 1 個入るだけのため実害なし。空ボード時の残留は SuggestRow 側の early return で遮断
    placeholderData: (prev: SuggestHit[] | undefined) => prev,
  });
}
