import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { expressionSeedsOptions } from "../hooks/api/expressions";
import { useSlotStore } from "../stores/slotStore";
import {
  deriveTags,
  draftFromSlot,
  guardMessages,
  linkSuggestions,
  toSlotTags,
} from "../utils/expressionDraft";
import type { ExpressionDraft } from "../utils/expressionDraft";
import type { ExpressionSeeds } from "../types/expressions";

interface ExpressionDesignerProps {
  onClose: () => void;
}

const CHIP =
  "cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] transition-colors";
const CHIP_OFF = "border-line text-muted hover:bg-s2";
const CHIP_ON = "border-accent bg-s3 text-fg";

// 表情デザイナー(M3 設計 §4): プリセット・パーツ・強度からドラフトを合成し、
// expression スロットへワンショット適用する(状態はモーダルローカル)
export function ExpressionDesigner({ onClose }: ExpressionDesignerProps) {
  const seedsQuery = useQuery(expressionSeedsOptions());
  const slots = useSlotStore((s) => s.slots);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const [draft, setDraft] = useState<ExpressionDraft>(() => draftFromSlot(slots.expression));
  const [emotion, setEmotion] = useState<string | null>(null);

  const seeds = seedsQuery.data;
  // ローディング/エラー中も共通シェル(ヘッダ+✕)を出し、閉じる手段を常に確保する(レビュー I2)
  if (seeds === undefined) {
    return (
      <div
        className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
        role="dialog"
        aria-label="表情デザイナー"
      >
        <div className="w-[420px] rounded-lg border border-line bg-s1">
          <header className="flex items-center justify-between border-b border-line px-4 py-2">
            <h2 className="text-sm font-bold">🎭 表情デザイナー</h2>
            <button
              type="button"
              aria-label="閉じる"
              onClick={onClose}
              className="cursor-pointer text-muted hover:text-fg"
            >
              ✕
            </button>
          </header>
          <p className="p-6 text-xs text-muted">
            {seedsQuery.isError ? "表情辞書を読み込めませんでした" : "読み込み中…"}
          </p>
        </div>
      </div>
    );
  }

  const tags = deriveTags(draft, seeds);
  const suggestions = linkSuggestions(tags, seeds.links);
  const guards = guardMessages(tags, seeds.guards);

  // 感情トグル: 同値の再クリックで「無指定」(null)へ戻す
  const toggleEmotion = (e: string) => setEmotion((current) => (current === e ? null : e));

  // プリセットトグル: 同値の再クリックで選択解除
  const togglePreset = (id: string) =>
    setDraft((d) => ({ ...d, presetId: d.presetId === id ? null : id }));

  // パーツ選択: 同値の再クリックで「そのまま」(キー削除)へ戻す。null =「なし」
  const togglePart = (groupId: string, tag: string | null) =>
    setDraft((d) => {
      const parts = { ...d.parts };
      if (groupId in parts && parts[groupId] === tag) {
        delete parts[groupId];
      } else {
        parts[groupId] = tag;
      }
      return { ...d, parts };
    });

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="表情デザイナー"
    >
      <div className="grid h-[640px] w-[900px] max-w-[95vw] grid-rows-[auto_1fr_auto] rounded-lg border border-line bg-s1">
        <header className="flex items-center justify-between border-b border-line px-4 py-2">
          <h2 className="text-sm font-bold">🎭 表情デザイナー</h2>
          <button
            type="button"
            aria-label="閉じる"
            onClick={onClose}
            className="cursor-pointer text-muted hover:text-fg"
          >
            ✕
          </button>
        </header>
        <div className="grid min-h-0 grid-cols-[1fr_340px]">
          <DesignerLeftPane
            seeds={seeds}
            draft={draft}
            emotion={emotion}
            onEmotion={toggleEmotion}
            onPreset={togglePreset}
            onPart={togglePart}
          />
          <DesignerRightPane
            seeds={seeds}
            draft={draft}
            tags={tags}
            suggestions={suggestions}
            guards={guards}
            onStrength={(value) => setDraft((d) => ({ ...d, strength: value }))}
            onAddExtra={(tag) => setDraft((d) => ({ ...d, extras: [...d.extras, tag] }))}
          />
        </div>
        <footer className="flex justify-end gap-2 border-t border-line px-4 py-2">
          <button
            type="button"
            onClick={() => setDraft(draftFromSlot([]))}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            リセット
          </button>
          <button
            type="button"
            disabled={tags.length === 0}
            onClick={() => {
              replaceSlot("expression", toSlotTags(draft, seeds));
              onClose();
            }}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3 disabled:cursor-default disabled:opacity-30"
          >
            表情スロットに適用
          </button>
        </footer>
      </div>
    </div>
  );
}

interface DesignerLeftPaneProps {
  seeds: ExpressionSeeds;
  draft: ExpressionDraft;
  emotion: string | null;
  onEmotion: (emotion: string) => void;
  onPreset: (presetId: string) => void;
  onPart: (groupId: string, tag: string | null) => void;
}

// 左ペイン: 感情グリッド+プリセットカード+パーツ8グループ(選択操作のみ。draft 更新は親に委譲)
function DesignerLeftPane({
  seeds,
  draft,
  emotion,
  onEmotion,
  onPreset,
  onPart,
}: DesignerLeftPaneProps) {
  // 感情チップは辞書の全分類(12 感情 + 無 = 13)。設計の「12分類」は 12 感情+無の意
  const emotions = [...new Set(seeds.presets.map((p) => p.emotion))];
  const variants = seeds.presets.filter((p) => emotion === null || p.emotion === emotion);

  return (
    <div className="min-h-0 overflow-y-auto border-r border-line p-4">
      <h3 className="mb-1.5 text-xs font-bold text-muted">感情</h3>
      <div className="mb-3 flex flex-wrap gap-1">
        {emotions.map((e) => (
          <button
            key={e}
            type="button"
            onClick={() => onEmotion(e)}
            className={`${CHIP} ${emotion === e ? CHIP_ON : CHIP_OFF}`}
          >
            {e}
          </button>
        ))}
      </div>
      <h3 className="mb-1.5 text-xs font-bold text-muted">プリセット</h3>
      <div className="mb-3 flex flex-col gap-1">
        {variants.map((p) => (
          <button
            key={p.id}
            type="button"
            onClick={() => onPreset(p.id)}
            className={`cursor-pointer rounded border px-2 py-1.5 text-left text-xs ${
              draft.presetId === p.id ? CHIP_ON : CHIP_OFF
            }`}
          >
            <span className="font-bold">
              {p.label}{" "}
              <span className="text-muted">
                ({p.emotion}・強度{p.intensity})
              </span>
            </span>
            <span className="block truncate font-mono text-[11px] text-muted">
              {p.tags.join(", ")}
            </span>
          </button>
        ))}
      </div>
      <h3 className="mb-1.5 text-xs font-bold text-muted">パーツ別調整</h3>
      {seeds.groups.map((g) => (
        <div key={g.id} className="mb-2" data-testid={`part-group-${g.id}`}>
          <p className="mb-1 text-[11px] text-muted">{g.label}</p>
          <div className="flex flex-wrap gap-1">
            <button
              type="button"
              onClick={() => onPart(g.id, null)}
              className={`${CHIP} ${
                g.id in draft.parts && draft.parts[g.id] === null ? CHIP_ON : CHIP_OFF
              }`}
            >
              なし
            </button>
            {g.tags.map((tag) => (
              <button
                key={tag}
                type="button"
                onClick={() => onPart(g.id, tag)}
                className={`${CHIP} ${draft.parts[g.id] === tag ? CHIP_ON : CHIP_OFF}`}
              >
                {tag}
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}

interface DesignerRightPaneProps {
  seeds: ExpressionSeeds;
  draft: ExpressionDraft;
  tags: string[];
  suggestions: { tag: string; reason: string }[];
  guards: string[];
  onStrength: (value: number) => void;
  onAddExtra: (tag: string) => void;
}

// 右ペイン: 構成中チップ+強度+連動サジェスト+ガード表示(表示のみ。draft 更新は親に委譲)
function DesignerRightPane({
  seeds,
  draft,
  tags,
  suggestions,
  guards,
  onStrength,
  onAddExtra,
}: DesignerRightPaneProps) {
  return (
    <div className="min-h-0 overflow-y-auto p-4">
      <h3 className="mb-1.5 text-xs font-bold text-muted">
        構成中のタグ({tags.length} 個 / 上限目安 {seeds.guards.max_tags})
      </h3>
      <div className="mb-3 flex flex-wrap gap-1" data-testid="designer-tags">
        {tags.map((tag) => (
          <span
            key={tag}
            className="rounded-lg border border-line bg-s2 px-2 py-1 font-mono text-xs"
          >
            {tag}
          </span>
        ))}
      </div>
      <label className="mb-3 block text-xs text-muted">
        全体強度 {draft.strength.toFixed(2)}(1.0 = 素通し。適用時に全タグへ統一)
        <input
          type="range"
          min="0.5"
          max="1.5"
          step="0.05"
          value={draft.strength}
          onChange={(e) => onStrength(Number(e.target.value))}
          className="w-full"
        />
      </label>
      {suggestions.length > 0 && (
        <div className="mb-3">
          <h3 className="mb-1.5 text-xs font-bold text-muted">連動サジェスト</h3>
          <div className="flex flex-wrap gap-1">
            {suggestions.map((s) => (
              <button
                key={s.tag}
                type="button"
                title={s.reason}
                onClick={() => onAddExtra(s.tag)}
                className={`${CHIP} border-dashed ${CHIP_OFF}`}
              >
                + {s.tag}
              </button>
            ))}
          </div>
        </div>
      )}
      {guards.length > 0 && (
        <div className="mb-3 flex flex-col gap-1" data-testid="designer-guards">
          {guards.map((m) => (
            <p key={m} className="rounded border border-warn/50 px-2 py-1 text-xs text-warn">
              {m}
            </p>
          ))}
        </div>
      )}
    </div>
  );
}
