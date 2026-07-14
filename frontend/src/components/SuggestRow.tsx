import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { defaultsOptions } from "../hooks/api/defaults";
import { suggestOptions } from "../hooks/api/suggest";
import type { DefaultTag } from "../types/defaults";
import type { ExpressionLink } from "../types/expressions";
import type { SlotAxis } from "../types/slots";
import type { SuggestAxis } from "../types/suggest";
import { linkSuggestions } from "../utils/expressionDraft";

// 定番チップは最大何件まで表示するか(M5 設計 §3「空スロットの縮退先」)
const MAX_DEFAULT_CHIPS = 5;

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

// 点線チップの共通スタイル(共起サジェスト・定番縮退の双方で流用)
const CHIP_CLASS =
  "cursor-pointer rounded-full border border-dashed border-line px-2.5 py-0.5 font-mono text-[11px] text-muted hover:bg-s2";

// 定番タグの title(07_data_rules: 機械翻訳は「機」バッジ付きで表示する規約を title でも守る)
function defaultTagTitle(tag: DefaultTag): string | undefined {
  if (tag.ja === null) {
    return undefined;
  }
  return tag.ja_source === "machine" ? `機: ${tag.ja}` : tag.ja;
}

// スロット直下の共起サジェスト行(m4-design §3 / M5 設計 §3)。状態は優先順位付きで以下の4通り:
// 1) 共起クエリ成功+候補あり → 従来どおり共起チップ(PMI/連動ラベル)
// 2) 共起クエリがロード中 → 定番への一時フォールバックでちらつかないよう何も描画しない
// 3) ボード空(共起クエリ無効)/ 成功0件 / エラー → 自軸の定番チップを最大5件(ボード搭載済みは除外)
// 4) defaults 未ロード・失敗・該当軸なし → 従来どおり何も描画しない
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
  const defaultsQuery = useQuery(defaultsOptions());
  // 連動一致(tag → reason)。links を持つのは expression 軸のみ
  const linked = useMemo(() => {
    if (links === undefined || expressionTags === undefined) {
      return new Map<string, string>();
    }
    return new Map(linkSuggestions(expressionTags, links).map((l) => [l.tag, l.reason]));
  }, [links, expressionTags]);

  // 状態2: ロード中(ボード空で共起クエリが disabled の間は fetchStatus が "idle" のままなので
  // ここには該当しない)。定番への一時フォールバックで表示がちらつくのを防ぐ
  if (query.isPending && query.fetchStatus !== "idle") {
    return null;
  }

  // 状態1: 共起クエリが成功して候補が残っている場合のみ共起チップを出す。
  // ボード空(inputTags 空)は enabled: false のため isSuccess でも placeholderData 残留の
  // 可能性があり、常に定番フォールバック側へ回す(§3「ボードが空の間は共起サジェストを出さない」)
  if (inputTags.length > 0 && query.isSuccess) {
    // 取得は limit 既定(10件)のまま、既存タグ除外後の先頭3件を表示(除外で欠けない余裕 — §3)
    const hits = (query.data ?? [])
      .filter((h) => !boardTags.has(h.name))
      .slice(0, expanded ? 10 : 3);
    if (hits.length > 0) {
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
              className={CHIP_CLASS}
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
  }

  // 状態3/4: 定番フォールバック。自軸の定番辞書が無ければ従来どおり何も出さない
  const axisDefaults = Array.isArray(defaultsQuery.data)
    ? defaultsQuery.data.find((a) => a.axis === axis)
    : undefined;
  if (axisDefaults === undefined) {
    return null;
  }
  const defaultTags = axisDefaults.groups
    .flatMap((g) => g.tags)
    .filter((t) => !boardTags.has(t.name))
    .slice(0, MAX_DEFAULT_CHIPS);
  if (defaultTags.length === 0) {
    return null;
  }
  return (
    <div className="mt-1.5 flex flex-wrap gap-1.5" data-testid={`suggest-row-${axis}`}>
      {defaultTags.map((t) => (
        <button
          key={t.name}
          type="button"
          aria-label={`${t.name} をサジェストから追加`}
          title={defaultTagTitle(t)}
          onClick={() => onAdd(axis, t.name)}
          className={CHIP_CLASS}
        >
          {`+ ${t.name} `}
          <span className="text-accent">定番</span>
        </button>
      ))}
    </div>
  );
}
