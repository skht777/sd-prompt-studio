import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef } from "react";
import { tagSearchOptions } from "../hooks/api/tags";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { useCatalogStore } from "../stores/catalogStore";
import { AXIS_FILTERS, AXIS_LABELS } from "../types/catalog";
import type { TagHit } from "../types/catalog";
import { GroupBrowser } from "./GroupBrowser";
import { TagRow } from "./TagRow";

const ROW_HEIGHT = 40;

interface TagCatalogProps {
  // 行クリックで選択タグを通知する(投入先の決定は呼び出し側 = slotRouting の責務)
  onSelect: (hit: TagHit) => void;
}

export function TagCatalog({ onSelect }: TagCatalogProps) {
  const query = useCatalogStore((s) => s.query);
  const setQuery = useCatalogStore((s) => s.setQuery);
  const axis = useCatalogStore((s) => s.axis);
  const setAxis = useCatalogStore((s) => s.setAxis);
  const debouncedQuery = useDebouncedValue(query, 300);
  // モードは生の query から導出(spec-tag-discovery §7.1): 空 = ブラウズ / 非空 = 検索。
  // debouncedQuery ではなく query で判定することで、openGroup/browseAxis の同期的な
  // query="" が即座にブラウズへ切り替わる(フェッチ自体は debouncedQuery で従来どおり抑制する)
  const isBrowse = query.trim() === "";
  const searchRef = useRef<HTMLInputElement>(null);
  const focusRequested = useCatalogStore((s) => s.searchFocusRequested);
  const clearSearchFocus = useCatalogStore((s) => s.clearSearchFocus);

  // StarterPanel の補助導線「キャラから」の予約を消費する(GroupBrowser の scrollTarget と同型)
  useEffect(() => {
    if (focusRequested) {
      searchRef.current?.focus();
      clearSearchFocus();
    }
  }, [focusRequested, clearSearchFocus]);

  return (
    <aside className="flex h-full flex-col border-r border-line bg-s1">
      <div className="p-3">
        <input
          ref={searchRef}
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="タグを検索(日本語可)"
          className="w-full rounded-lg border border-line bg-s2 px-3 py-2 text-sm"
        />
      </div>
      <div className="flex flex-wrap gap-1.5 px-3 pb-2">
        {AXIS_FILTERS.map((a) => (
          <button
            key={a}
            type="button"
            onClick={() => setAxis(axis === a ? null : a)}
            className={`rounded-full border px-2.5 py-0.5 text-xs ${
              axis === a ? "border-accent bg-s3 text-fg" : "border-line text-muted hover:bg-s2"
            }`}
          >
            {AXIS_LABELS[a]}
          </button>
        ))}
      </div>
      {isBrowse ? (
        <GroupBrowser onSelect={onSelect} />
      ) : (
        <SearchResults query={debouncedQuery} onSelect={onSelect} />
      )}
    </aside>
  );
}

interface SearchResultsProps {
  query: string;
  onSelect: (hit: TagHit) => void;
}

// 検索モードの結果リスト(従来挙動。仮想スクロール + TagRow)
function SearchResults({ query, onSelect }: SearchResultsProps) {
  const axis = useCatalogStore((s) => s.axis);
  const search = useQuery(tagSearchOptions(query, axis));
  const hits = search.data ?? [];

  const scrollRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: hits.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    // scroll 要素の実測が入るまでの初期矩形(jsdom の実測 0 はテスト側で offset をスタブして補う)
    initialRect: { width: 290, height: 600 },
  });

  return (
    <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto">
      <div className="relative" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((row) => {
          const hit = hits[row.index];
          return (
            <TagRow
              key={hit.name}
              name={hit.name}
              ja={hit.ja}
              jaSource={hit.ja_source}
              postCount={hit.post_count}
              onSelect={() => onSelect(hit)}
              style={{ height: ROW_HEIGHT, transform: `translateY(${row.start}px)` }}
            />
          );
        })}
      </div>
      {search.isSuccess && hits.length === 0 && query.trim() !== "" && (
        <p className="p-4 text-xs text-muted">該当するタグがありません</p>
      )}
    </div>
  );
}
