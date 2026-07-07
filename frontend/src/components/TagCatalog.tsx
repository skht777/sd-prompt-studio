import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useRef, useState } from "react";
import { tagSearchOptions } from "../hooks/api/tags";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { AXIS_FILTERS } from "../types/catalog";
import type { AxisFilter, TagHit } from "../types/catalog";
import { formatPostCount } from "../utils/format";

const AXIS_LABELS: Record<AxisFilter, string> = {
  appearance: "容姿",
  expression: "表情",
  attire: "服装",
  activity: "行為",
  nsfw_act: "NSFW",
  framing: "構図",
  location: "場所",
  time_weather: "時間",
  other: "その他",
  character: "キャラ",
  artist: "画風",
};

const ROW_HEIGHT = 40;

interface TagCatalogProps {
  // 行クリックで選択タグを通知する(投入先の決定は呼び出し側 = slotRouting の責務)
  onSelect: (hit: TagHit) => void;
}

export function TagCatalog({ onSelect }: TagCatalogProps) {
  const [query, setQuery] = useState("");
  const [axis, setAxis] = useState<AxisFilter | null>(null);
  const debouncedQuery = useDebouncedValue(query, 300);
  const search = useQuery(tagSearchOptions(debouncedQuery, axis));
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
    <aside className="flex h-full flex-col border-r border-line bg-s1">
      <div className="p-3">
        <input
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
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto">
        <div className="relative" style={{ height: virtualizer.getTotalSize() }}>
          {virtualizer.getVirtualItems().map((row) => {
            const hit = hits[row.index];
            return (
              <button
                key={hit.name}
                type="button"
                onClick={() => onSelect(hit)}
                className="absolute inset-x-0 flex w-full cursor-pointer items-center gap-2 border-t border-line/50 px-3 text-left text-sm hover:bg-s2"
                style={{ height: ROW_HEIGHT, transform: `translateY(${row.start}px)` }}
              >
                <span className="truncate font-mono">{hit.name}</span>
                {hit.ja !== null && (
                  <span className="truncate text-xs text-muted">
                    {hit.ja}
                    {hit.ja_source === "machine" && (
                      <span className="ml-1 rounded border border-line px-0.5 text-[9px]">機</span>
                    )}
                  </span>
                )}
                <span className="ml-auto font-mono text-xs text-muted">
                  {formatPostCount(hit.post_count)}
                </span>
              </button>
            );
          })}
        </div>
        {search.isSuccess && hits.length === 0 && debouncedQuery.trim() !== "" && (
          <p className="p-4 text-xs text-muted">該当するタグがありません</p>
        )}
      </div>
    </aside>
  );
}
