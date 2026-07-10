import { useQuery } from "@tanstack/react-query";
import type { RefObject } from "react";
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { tagDetailOptions } from "../hooks/api/tags";
import { useCatalogStore } from "../stores/catalogStore";
import { AXIS_LABELS, catalogAxisToFilter } from "../types/catalog";
import { formatPostCount } from "../utils/format";

interface TagInfoPopoverProps {
  name: string;
  /** トリガー(ⓘ)要素。座標算出の基準にする */
  anchorRef: RefObject<HTMLElement | null>;
  onClose: () => void;
}

// ビューポート端の最小マージン / トリガーとの隙間(px)
const VIEWPORT_MARGIN = 8;
const ANCHOR_GAP = 4;

// タグの axis 値 → 表示用の軸バッジラベル(未分類・未知の軸は非表示)
function axisBadgeLabel(axis: string | null): string | null {
  if (axis === null) {
    return null;
  }
  const filter = catalogAxisToFilter(axis);
  return filter === null ? null : AXIS_LABELS[filter];
}

// タグ詳細ポップオーバー(spec-tag-discovery §7.2)。
// スクロール枠(overflow-y-auto)にクリップされないよう body 直下へ Portal + fixed 配置し、
// トリガー(ⓘ)の矩形から下方向・右端揃えで座標算出する:
// - 水平: ポップオーバー右端をトリガー右端に合わせ、ビューポート内にクランプ
// - 垂直: 下方向に開き、下端がはみ出すなら上方向へフリップ
// - scroll(キャプチャ段階で全祖先)/resize に追従して再計算
// 所属グループチップのクリックでカタログのブラウズモードへジャンプする(横歩き)
export function TagInfoPopover({ name, anchorRef, onClose }: TagInfoPopoverProps) {
  const detail = useQuery(tagDetailOptions(name));
  const openGroup = useCatalogStore((s) => s.openGroup);
  const d = detail.data;
  const axisLabel = d === undefined ? null : axisBadgeLabel(d.axis);

  const popoverRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  const updatePosition = useCallback(() => {
    const anchor = anchorRef.current;
    const popover = popoverRef.current;
    if (anchor === null || popover === null) {
      return;
    }
    const rect = anchor.getBoundingClientRect();
    const { offsetWidth: w, offsetHeight: h } = popover;

    // 右端揃え + 水平クランプ
    let left = rect.right - w;
    left = Math.min(Math.max(left, VIEWPORT_MARGIN), window.innerWidth - w - VIEWPORT_MARGIN);

    // 下方向。下端がはみ出し、かつ上に収まる余地があれば上へフリップ
    let top = rect.bottom + ANCHOR_GAP;
    const overflowsBottom = top + h > window.innerHeight - VIEWPORT_MARGIN;
    const fitsAbove = rect.top - ANCHOR_GAP - h >= VIEWPORT_MARGIN;
    if (overflowsBottom && fitsAbove) {
      top = rect.top - ANCHOR_GAP - h;
    }
    setPos({ left, top });
  }, [anchorRef]);

  // 初期配置 + scroll/resize 追従。scroll はキャプチャ段階で全祖先のスクロールを拾う
  useLayoutEffect(() => {
    updatePosition();
    window.addEventListener("scroll", updatePosition, true);
    window.addEventListener("resize", updatePosition);
    return () => {
      window.removeEventListener("scroll", updatePosition, true);
      window.removeEventListener("resize", updatePosition);
    };
  }, [updatePosition]);

  // 非同期でタグ詳細が届き高さが変わったらフリップ判定をやり直す
  useLayoutEffect(() => {
    updatePosition();
  }, [updatePosition, d, detail.isError]);

  return createPortal(
    <div
      ref={popoverRef}
      data-testid="tag-info-popover"
      // 位置はランタイム計算値のため inline(frontend-react 規約の許容例外)。
      // 座標確定前は hidden にして (0,0) での一瞬のちらつきを防ぐ
      style={{
        position: "fixed",
        left: pos?.left ?? 0,
        top: pos?.top ?? 0,
        visibility: pos === null ? "hidden" : "visible",
      }}
      className="z-30 w-64 rounded-lg border border-line bg-s2 p-3 shadow-lg"
    >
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
    </div>,
    document.body,
  );
}
