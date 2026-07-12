import { useRef, useState } from "react";
import type { ReactNode } from "react";
import { SLOT_LABELS } from "../types/slots";
import type { SlotAxis, SlotTag } from "../types/slots";
import { TagInfoPopover } from "./TagInfoPopover";
import { WeightPopover } from "./WeightPopover";

interface SlotSectionProps {
  axis: SlotAxis;
  tags: SlotTag[];
  onRemove: (axis: SlotAxis, name: string) => void;
  onMoveUp: (axis: SlotAxis, index: number) => void;
  onMoveDown: (axis: SlotAxis, index: number) => void;
  /** 静的シードのトグルチップ(subject/rating 用) */
  seedChips?: string[];
  onSeedChipToggle?: (axis: SlotAxis, name: string) => void;
  /** 見出し右端の追加導線(M3a: expression 軸の表情デザイナー起動ボタン等) */
  headerAction?: ReactNode;
  /** スロット直下の共起サジェスト行(M4a。SlotBoard が SuggestRow を渡す) */
  suggestRow?: ReactNode;
}

export function SlotSection({
  axis,
  tags,
  onRemove,
  onMoveUp,
  onMoveDown,
  seedChips,
  onSeedChipToggle,
  headerAction,
  suggestRow,
}: SlotSectionProps) {
  const [openWeight, setOpenWeight] = useState<string | null>(null);
  const [openInfo, setOpenInfo] = useState<string | null>(null);
  // 開いている ⓘ の要素。クリック時に取り込み、ポップオーバーの座標算出基準にする
  const infoAnchorRef = useRef<HTMLButtonElement | null>(null);

  return (
    <section className="border-b border-line/50 px-4 py-2" data-testid={`slot-${axis}`}>
      <div className="mb-1.5 flex items-center justify-between">
        <h3 className="text-xs font-bold text-muted">{SLOT_LABELS[axis]}</h3>
        {headerAction}
      </div>
      {seedChips !== undefined && seedChips.length > 0 && (
        <div className="mb-1.5 flex flex-wrap gap-1">
          {seedChips.map((name) => {
            const isActive = tags.some((t) => t.name === name);
            return (
              <button
                key={name}
                type="button"
                aria-label={`${name} を${isActive ? "外す" : "追加"}`}
                onClick={() => onSeedChipToggle?.(axis, name)}
                className={`cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] ${
                  isActive ? "border-accent bg-s3 text-fg" : "border-line text-muted hover:bg-s2"
                }`}
              >
                {name}
              </button>
            );
          })}
        </div>
      )}
      {tags.length === 0 ? (
        <p className="text-xs text-muted/60">カタログからタグを追加</p>
      ) : (
        <ul className="flex flex-wrap gap-1.5">
          {tags.map((tag, i) => (
            <li
              key={tag.name}
              className="relative flex items-center gap-1 rounded-lg border border-line bg-s2 px-2 py-1 text-xs"
            >
              <button
                type="button"
                aria-label={`${tag.name} の重みを編集`}
                onClick={() => setOpenWeight(openWeight === tag.name ? null : tag.name)}
                className="cursor-pointer font-mono hover:text-accent"
              >
                {tag.name}
                {tag.weight !== undefined && (
                  <span className="text-accent">:{formatWeight(tag.weight)}</span>
                )}
              </button>
              {openWeight === tag.name && (
                <WeightPopover axis={axis} tag={tag} onClose={() => setOpenWeight(null)} />
              )}
              <button
                type="button"
                aria-label={`${tag.name} の詳細`}
                onClick={(e) => {
                  infoAnchorRef.current = e.currentTarget;
                  setOpenInfo(openInfo === tag.name ? null : tag.name);
                }}
                className="cursor-pointer text-muted hover:text-fg"
              >
                ⓘ
              </button>
              {openInfo === tag.name && (
                <TagInfoPopover
                  name={tag.name}
                  anchorRef={infoAnchorRef}
                  onClose={() => setOpenInfo(null)}
                />
              )}
              <button
                type="button"
                aria-label={`${tag.name} を上へ`}
                disabled={i === 0}
                onClick={() => onMoveUp(axis, i)}
                className="cursor-pointer text-muted hover:text-fg disabled:cursor-default disabled:opacity-30"
              >
                ↑
              </button>
              <button
                type="button"
                aria-label={`${tag.name} を下へ`}
                disabled={i === tags.length - 1}
                onClick={() => onMoveDown(axis, i)}
                className="cursor-pointer text-muted hover:text-fg disabled:cursor-default disabled:opacity-30"
              >
                ↓
              </button>
              <button
                type="button"
                aria-label={`${tag.name} を削除`}
                onClick={() => {
                  // 削除対象タグ名でポップオーバーが開いていれば先に閉じる。
                  // 閉じずに onRemove だけ呼ぶと、同名タグを再追加した際に
                  // 操作なしでポップオーバーが再表示されてしまう(state が tag.name 一致のまま残るため)
                  if (openWeight === tag.name) {
                    setOpenWeight(null);
                  }
                  if (openInfo === tag.name) {
                    setOpenInfo(null);
                  }
                  onRemove(axis, tag.name);
                }}
                className="cursor-pointer text-muted hover:text-error"
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      )}
      {suggestRow}
    </section>
  );
}

// 表示用の重み整形(0.80 → 0.8、1.25 はそのまま)
function formatWeight(w: number): string {
  return w.toFixed(2).replace(/0$/u, "").replace(/\.$/u, "");
}
