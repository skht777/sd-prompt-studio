import { useQuery } from "@tanstack/react-query";
import { tagDetailOptions } from "../hooks/api/tags";
import { useCatalogStore } from "../stores/catalogStore";
import { AXIS_LABELS, catalogAxisToFilter } from "../types/catalog";
import { formatPostCount } from "../utils/format";

interface TagInfoPopoverProps {
  name: string;
  onClose: () => void;
}

// タグの axis 値 → 表示用の軸バッジラベル(未分類・未知の軸は非表示)
function axisBadgeLabel(axis: string | null): string | null {
  if (axis === null) {
    return null;
  }
  const filter = catalogAxisToFilter(axis);
  return filter === null ? null : AXIS_LABELS[filter];
}

// タグ詳細ポップオーバー(spec-tag-discovery §7.2)。
// 所属グループチップのクリックでカタログのブラウズモードへジャンプする(横歩き)
export function TagInfoPopover({ name, onClose }: TagInfoPopoverProps) {
  const detail = useQuery(tagDetailOptions(name));
  const openGroup = useCatalogStore((s) => s.openGroup);
  const d = detail.data;
  const axisLabel = d === undefined ? null : axisBadgeLabel(d.axis);

  return (
    <div className="absolute top-full right-0 z-10 mt-1 w-64 rounded-lg border border-line bg-s2 p-3 shadow-lg">
      <div className="mb-1 flex items-center justify-between gap-2">
        <span className="truncate font-mono text-xs">{name}</span>
        <button
          type="button"
          onClick={onClose}
          aria-label="詳細を閉じる"
          className="cursor-pointer text-xs text-muted hover:text-fg"
        >
          ×
        </button>
      </div>
      {detail.isError && <p className="text-xs text-muted/60">カタログに未収載のタグです</p>}
      {d !== undefined && (
        <>
          <p className="mb-2 text-xs text-muted">
            {d.ja ?? "—"} ・ {formatPostCount(d.post_count)} posts
            {axisLabel !== null && (
              <span className="ml-1 rounded-full border border-line px-1.5">{axisLabel}</span>
            )}
          </p>
          {d.groups.length > 0 ? (
            <div className="flex flex-wrap gap-1">
              {d.groups.map((g) => (
                <button
                  key={g.slug}
                  type="button"
                  onClick={() => {
                    openGroup(g.slug, catalogAxisToFilter(g.axis));
                    onClose();
                  }}
                  className="cursor-pointer rounded-full border border-line px-2 py-0.5 text-[11px] text-muted hover:bg-s3 hover:text-fg"
                >
                  {g.label}
                </button>
              ))}
            </div>
          ) : (
            <p className="text-xs text-muted/60">所属グループなし</p>
          )}
        </>
      )}
    </div>
  );
}
