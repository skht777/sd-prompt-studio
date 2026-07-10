import type { CSSProperties } from "react";
import { useRef, useState } from "react";
import { formatPostCount } from "../utils/format";
import { TagInfoPopover } from "./TagInfoPopover";

interface TagRowProps {
  name: string;
  ja: string | null;
  jaSource: string | null;
  postCount: number;
  onSelect: () => void;
  style?: CSSProperties;
  /** グループブラウズのネスト段数(1段 = 12px) */
  indent?: number;
}

// カタログのタグ1行(検索結果・グループブラウズ共用)。行クリック = スロット投入
export function TagRow({
  name,
  ja,
  jaSource,
  postCount,
  onSelect,
  style,
  indent = 0,
}: TagRowProps) {
  const [infoOpen, setInfoOpen] = useState(false);
  const infoBtnRef = useRef<HTMLButtonElement>(null);
  return (
    <div
      className="group absolute inset-x-0 flex cursor-pointer items-center border-t border-line/50 text-sm hover:bg-s2"
      style={{ ...style, paddingLeft: indent * 12 }}
      onClick={onSelect}
    >
      <button
        type="button"
        className="flex h-full min-w-0 flex-1 cursor-pointer items-center gap-2 px-3 text-left"
      >
        <span className="truncate font-mono">{name}</span>
        {ja !== null && (
          <span className="truncate text-xs text-muted">
            {ja}
            {jaSource === "machine" && (
              <span className="ml-1 rounded border border-line px-0.5 text-[9px]">機</span>
            )}
          </span>
        )}
        <span className="ml-auto font-mono text-xs text-muted">{formatPostCount(postCount)}</span>
      </button>
      {/* ⓘ 領域とポップオーバーは行クリック=投入の対象外。stopPropagation で外側 div への
          誤発火(グループチップのブラウズジャンプ等)を防ぐ。ポップオーバーは body 直下へ
          Portal されるが、React ツリー上はこの div を親とするため合成イベントもここで止まる */}
      <div className="pr-2" onClick={(e) => e.stopPropagation()}>
        <button
          ref={infoBtnRef}
          type="button"
          aria-label={`${name} の詳細`}
          onClick={() => setInfoOpen((v) => !v)}
          className="cursor-pointer text-xs text-muted opacity-0 hover:text-fg focus:opacity-100 group-hover:opacity-100"
        >
          ⓘ
        </button>
        {infoOpen && (
          <TagInfoPopover name={name} anchorRef={infoBtnRef} onClose={() => setInfoOpen(false)} />
        )}
      </div>
    </div>
  );
}
