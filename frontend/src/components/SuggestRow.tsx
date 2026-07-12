import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { suggestOptions } from "../hooks/api/suggest";
import type { ExpressionLink } from "../types/expressions";
import type { SlotAxis } from "../types/slots";
import type { SuggestAxis } from "../types/suggest";
import { linkSuggestions } from "../utils/expressionDraft";

interface SuggestRowProps {
  axis: SuggestAxis;
  /** 入力タグ(SlotBoard で SUGGEST_INPUT_AXES から収集し debounce 済み) */
  inputTags: string[];
  /** ボード全体の既存タグ(候補から除外する — m4-design §2) */
  boardTags: Set<string>;
  /** ✨ リンクで展開中(10 件)。通常は 3 件 */
  expanded: boolean;
  /** expression 軸のみ: links.yaml 由来の連動ルール(連動ラベル優先表示 — §3) */
  links?: ExpressionLink[];
  /** expression 軸のみ: ボードの表情タグ(連動判定の入力) */
  expressionTags?: string[];
  onAdd: (axis: SlotAxis, name: string) => void;
}

// スロット直下の共起サジェスト行(m4-design §3)。候補ゼロ・入力ゼロでは何も描画しない
export function SuggestRow({
  axis,
  inputTags,
  boardTags,
  expanded,
  links,
  expressionTags,
  onAdd,
}: SuggestRowProps) {
  const query = useQuery(suggestOptions(inputTags, axis));
  // 連動一致(tag → reason)。links を持つのは expression 軸のみ
  const linked = useMemo(() => {
    if (links === undefined || expressionTags === undefined) {
      return new Map<string, string>();
    }
    return new Map(linkSuggestions(expressionTags, links).map((l) => [l.tag, l.reason]));
  }, [links, expressionTags]);
  // 入力ゼロ(空ボード)では行を出さない。placeholderData が前回候補を保持し続けるため
  // enabled ガードだけでは消えない(§3「ボードが空の間はサジェスト行を出さない」)
  if (inputTags.length === 0) {
    return null;
  }
  // 取得は limit 既定(10 件)のまま、既存タグ除外後の先頭 3 件を表示(除外で欠けない余裕 — §3)
  const hits = (query.data ?? []).filter((h) => !boardTags.has(h.name)).slice(0, expanded ? 10 : 3);
  if (hits.length === 0) {
    return null;
  }
  return (
    <div className="mt-1.5 flex flex-wrap gap-1.5" data-testid={`suggest-row-${axis}`}>
      {hits.map((h) => (
        <button
          key={h.name}
          type="button"
          aria-label={`${h.name} をサジェストから追加`}
          // 機械翻訳を無印で表示しない規約(07_data_rules)は title でも守る
          title={
            linked.get(h.name) ??
            (h.ja === null ? undefined : h.ja_source === "machine" ? `機: ${h.ja}` : h.ja)
          }
          onClick={() => onAdd(axis, h.name)}
          className="cursor-pointer rounded-full border border-dashed border-line px-2.5 py-0.5 font-mono text-[11px] text-muted hover:bg-s2"
        >
          {`+ ${h.name} `}
          <span className="text-accent">
            {linked.has(h.name) ? "連動" : `PMI ${h.pmi.toFixed(1)}`}
          </span>
        </button>
      ))}
    </div>
  );
}
