import { useQueries, useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef } from "react";
import { defaultsOptions } from "../hooks/api/defaults";
import { groupsOptions, groupTagsOptions } from "../hooks/api/groups";
import { useCatalogStore } from "../stores/catalogStore";
import { AXIS_FILTERS, AXIS_LABELS, catalogAxisToFilter } from "../types/catalog";
import type { AxisFilter, TagGroupNode, TagHit } from "../types/catalog";
import type { AxisDefaults, DefaultTag } from "../types/defaults";
import { TagRow } from "./TagRow";

const ROW_HEIGHT = 40;
// 「定番」ピン留め行(default-group の label で判別)の下は固定2段ネスト
// (DefaultGroup 見出し → タグ)なので depth を持たず、既存 group/tag のインデント式
// (見出し: 12 + depth*12 / タグ: indent*12)にそろえた固定値で描く
const DEFAULT_PIN_LABEL = "定番";
const DEFAULT_GROUP_LABEL_PADDING = 12 + 1 * 12;
const DEFAULT_TAG_INDENT = 2;

type BrowserRow =
  | { kind: "axis"; axis: AxisFilter }
  | { kind: "group"; node: TagGroupNode; depth: number }
  | { kind: "tag"; hit: TagHit; depth: number; parentSlug: string }
  | { kind: "pending"; slug: string; depth: number; isError: boolean }
  | { kind: "default-group"; axis: AxisFilter; label: string }
  | { kind: "default-tag"; axis: AxisFilter; tag: DefaultTag };

interface GroupBrowserProps {
  onSelect: (hit: TagHit) => void;
}

// グループメンバー取得の結果(成功データ・失敗フラグ込み)
interface MemberEntry {
  hits?: TagHit[];
  isError: boolean;
}

// ツリー + 展開状態を仮想スクロール用のフラット行列へ変換する
function flatten(
  nodes: TagGroupNode[],
  expanded: ReadonlySet<string>,
  members: ReadonlyMap<string, MemberEntry>,
  depth: number,
): BrowserRow[] {
  const rows: BrowserRow[] = [];
  for (const node of nodes) {
    rows.push({ kind: "group", node, depth });
    if (expanded.has(node.slug)) {
      rows.push(...flatten(node.children, expanded, members, depth + 1));
      const entry = members.get(node.slug);
      if (entry?.hits === undefined) {
        rows.push({
          kind: "pending",
          slug: node.slug,
          depth: depth + 1,
          isError: entry?.isError ?? false,
        });
      } else {
        rows.push(
          ...entry.hits.map((hit) => ({
            kind: "tag" as const,
            hit,
            depth: depth + 1,
            parentSlug: node.slug,
          })),
        );
      }
    }
  }
  return rows;
}

// ツリーに実在する slug の集合(軸切替後、旧軸の展開記憶を持つ slug へのフェッチを止めるため)
function collectSlugs(nodes: TagGroupNode[]): Set<string> {
  const out = new Set<string>();
  const walk = (list: TagGroupNode[]) => {
    for (const node of list) {
      out.add(node.slug);
      walk(node.children);
    }
  };
  walk(nodes);
  return out;
}

// scrollTarget の祖先列(横歩きジャンプで親を展開するため)
function pathTo(nodes: TagGroupNode[], slug: string): string[] | null {
  for (const node of nodes) {
    if (node.slug === slug) {
      return [node.slug];
    }
    const sub = pathTo(node.children, slug);
    if (sub !== null) {
      return [node.slug, ...sub];
    }
  }
  return null;
}

// DefaultTag は axis/category/matched_via を持たないため、既存の onSelect(hit: TagHit)
// 経路に載せるための最小限の詰め替え。category は defaults の軸が character/style を
// 含まないため一般(0)固定。axis は routeTag の CONTENT_AXES 表が catalog の生値
// (other のみ other_content)をキーに持つため、その形へ変換して確実に defaults の
// axis へ振り分けられるようにする
function toTagHit(tag: DefaultTag, axis: AxisFilter): TagHit {
  return {
    name: tag.name,
    ja: tag.ja,
    ja_source: tag.ja_source as TagHit["ja_source"],
    axis: axis === "other" ? "other_content" : axis,
    category: 0,
    post_count: tag.post_count ?? 0,
    matched_via: "group",
  };
}

// 軸1つ分の「定番」ピン留め行を合成する(既存グループ行の前に差し込む想定)。
// 未展開なら「定番」ヘッダ1行のみ、展開時は DefaultGroup ごとの見出し+タグ行を続ける
function buildDefaultRows(
  axis: AxisFilter,
  axisDefaults: AxisDefaults | undefined,
  expanded: ReadonlySet<string>,
): BrowserRow[] {
  if (axisDefaults === undefined) {
    return [];
  }
  const rows: BrowserRow[] = [{ kind: "default-group", axis, label: DEFAULT_PIN_LABEL }];
  if (expanded.has(`defaults:${axis}`)) {
    for (const group of axisDefaults.groups) {
      rows.push(
        { kind: "default-group", axis, label: group.label },
        ...group.tags.map((tag) => ({ kind: "default-tag" as const, axis, tag })),
      );
    }
  }
  return rows;
}

// ブラウズモード(クエリ空)のカタログ本体: 軸 → グループ → タグ(§1.5 トップダウン)
export function GroupBrowser({ onSelect }: GroupBrowserProps) {
  const axis = useCatalogStore((s) => s.axis);
  const expandedGroups = useCatalogStore((s) => s.expandedGroups);
  const toggleGroup = useCatalogStore((s) => s.toggleGroup);
  const expandGroups = useCatalogStore((s) => s.expandGroups);
  const scrollTarget = useCatalogStore((s) => s.scrollTarget);
  const clearScrollTarget = useCatalogStore((s) => s.clearScrollTarget);

  const groups = useQuery(groupsOptions(axis));
  const defaults = useQuery(defaultsOptions());
  // クエリ失敗・未ロード・想定外形状(配列でない)は軸なしの Map のまま
  // (定番行を出さず既存表示へ縮退)
  const defaultsByAxis = useMemo(() => {
    const map = new Map<AxisFilter, AxisDefaults>();
    if (!defaults.isSuccess || !Array.isArray(defaults.data)) {
      return map;
    }
    for (const a of defaults.data) {
      const filter = catalogAxisToFilter(a.axis);
      if (filter !== null) {
        map.set(filter, a);
      }
    }
    return map;
  }, [defaults.isSuccess, defaults.data]);
  const expandedSet = useMemo(() => new Set(expandedGroups), [expandedGroups]);
  // 展開状態の記憶(expandedGroups)自体は軸切替をまたいで保持するが、
  // メンバーフェッチは現在のツリーに実在する slug のみへ限定する
  const treeSlugs = useMemo(() => collectSlugs(groups.data ?? []), [groups.data]);
  const activeExpandedGroups = useMemo(
    () => expandedGroups.filter((slug) => treeSlugs.has(slug)),
    [expandedGroups, treeSlugs],
  );
  const memberQueries = useQueries({
    queries: activeExpandedGroups.map((slug) => groupTagsOptions(slug)),
  });
  const members = useMemo(() => {
    const map = new Map<string, MemberEntry>();
    activeExpandedGroups.forEach((slug, i) => {
      const q = memberQueries[i];
      map.set(slug, { hits: q?.data, isError: q?.isError ?? false });
    });
    return map;
  }, [activeExpandedGroups, memberQueries]);

  const rows = useMemo<BrowserRow[]>(() => {
    const tree = groups.data ?? [];
    if (axis !== null) {
      return [
        ...buildDefaultRows(axis, defaultsByAxis.get(axis), expandedSet),
        ...flatten(tree, expandedSet, members, 0),
      ];
    }
    // 軸未選択: 軸見出しを挟んだ全体マップ(AXIS_FILTERS の定義順)
    const out: BrowserRow[] = [];
    for (const a of AXIS_FILTERS) {
      const forAxis = tree.filter((n) => catalogAxisToFilter(n.axis) === a);
      if (forAxis.length > 0) {
        out.push(
          { kind: "axis", axis: a },
          ...buildDefaultRows(a, defaultsByAxis.get(a), expandedSet),
          ...flatten(forAxis, expandedSet, members, 0),
        );
      }
    }
    return out;
  }, [groups.data, axis, expandedSet, members, defaultsByAxis]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    initialRect: { width: 290, height: 600 },
  });

  // 横歩きジャンプ: ツリー到着後に祖先を展開し、対象グループ行へスクロールする
  useEffect(() => {
    if (scrollTarget === null || groups.data === undefined) {
      return;
    }
    const path = pathTo(groups.data, scrollTarget);
    if (path !== null && path.some((slug) => !expandedSet.has(slug))) {
      expandGroups(path);
      // 展開反映後の再実行でスクロールする
      return;
    }
    const index = rows.findIndex((r) => r.kind === "group" && r.node.slug === scrollTarget);
    if (index !== -1) {
      virtualizer.scrollToIndex(index);
    }
    clearScrollTarget();
  }, [scrollTarget, groups.data, rows, expandedSet, expandGroups, clearScrollTarget, virtualizer]);

  return (
    <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto">
      <div className="relative" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((vrow) => {
          const row = rows[vrow.index];
          const style = { height: ROW_HEIGHT, transform: `translateY(${vrow.start}px)` };
          if (row.kind === "axis") {
            return (
              <h4
                key={`axis-${row.axis}`}
                className="absolute inset-x-0 flex items-center px-3 text-xs font-bold text-muted"
                style={style}
              >
                {AXIS_LABELS[row.axis]}
              </h4>
            );
          }
          if (row.kind === "default-group" && row.label === DEFAULT_PIN_LABEL) {
            const slug = `defaults:${row.axis}`;
            const isOpen = expandedSet.has(slug);
            return (
              <button
                key={`default-pin-${row.axis}`}
                type="button"
                onClick={() => toggleGroup(slug)}
                className="absolute inset-x-0 flex cursor-pointer items-center gap-2 border-t border-line/50 px-3 text-left text-sm hover:bg-s2"
                style={{ ...style, paddingLeft: 12 }}
              >
                <span className="text-xs text-accent">{isOpen ? "▾" : "▸"}</span>
                <span className="text-accent" aria-hidden="true">
                  📌
                </span>
                <span className="truncate font-semibold text-accent">{DEFAULT_PIN_LABEL}</span>
              </button>
            );
          }
          if (row.kind === "default-group") {
            return (
              <p
                key={`default-label-${row.axis}-${row.label}`}
                className="absolute inset-x-0 flex items-center px-3 text-xs font-semibold text-muted"
                style={{ ...style, paddingLeft: DEFAULT_GROUP_LABEL_PADDING }}
              >
                {row.label}
              </p>
            );
          }
          if (row.kind === "default-tag") {
            return (
              <TagRow
                key={`default-tag-${row.axis}-${row.tag.name}`}
                name={row.tag.name}
                ja={row.tag.ja}
                jaSource={row.tag.ja_source}
                postCount={row.tag.post_count ?? 0}
                onSelect={() => onSelect(toTagHit(row.tag, row.axis))}
                style={style}
                indent={DEFAULT_TAG_INDENT}
              />
            );
          }
          if (row.kind === "group") {
            const isOpen = expandedSet.has(row.node.slug);
            return (
              <button
                key={`group-${row.node.slug}`}
                type="button"
                onClick={() => toggleGroup(row.node.slug)}
                className="absolute inset-x-0 flex cursor-pointer items-center gap-2 border-t border-line/50 px-3 text-left text-sm hover:bg-s2"
                style={{ ...style, paddingLeft: 12 + row.depth * 12 }}
              >
                <span className="text-xs text-muted">{isOpen ? "▾" : "▸"}</span>
                <span className="truncate">{row.node.label}</span>
                {row.node.tag_count > 0 && (
                  <span className="ml-auto font-mono text-xs text-muted">{row.node.tag_count}</span>
                )}
              </button>
            );
          }
          if (row.kind === "pending") {
            return (
              <p
                key={`pending-${row.slug}`}
                className="absolute inset-x-0 flex items-center px-3 text-xs text-muted/60"
                style={{ ...style, paddingLeft: 12 + row.depth * 12 }}
              >
                {row.isError ? "取得に失敗しました" : "読み込み中…"}
              </p>
            );
          }
          return (
            <TagRow
              key={`tag-${row.parentSlug}-${row.hit.name}`}
              name={row.hit.name}
              ja={row.hit.ja}
              jaSource={row.hit.ja_source}
              postCount={row.hit.post_count}
              onSelect={() => onSelect(row.hit)}
              style={style}
              indent={row.depth}
            />
          );
        })}
      </div>
      {groups.isSuccess && rows.length === 0 && (
        <p className="p-4 text-xs text-muted">
          {axis === null ? "グループがありません" : "この軸のグループはまだありません"}
        </p>
      )}
    </div>
  );
}
