import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { lorasListOptions } from "../hooks/api/loras";
import { styleSeedsOptions } from "../hooks/api/styles";
import { tagSearchOptions } from "../hooks/api/tags";
import { useDebouncedValue } from "../hooks/useDebouncedValue";
import { useSlotStore } from "../stores/slotStore";
import type { TagHit } from "../types/catalog";
import type { Lora, LoraRef } from "../types/loras";
import type { SlotTag } from "../types/slots";
import type { ArtistBands, StyleSeeds } from "../types/styles";
import { formatPostCount } from "../utils/format";
import { LoraPane } from "./StyleDesignerLoraPane";

interface StyleDesignerProps {
  onClose: () => void;
}

interface StyleDraft {
  /** アーティストタグのブレンド(重み付き) */
  blend: { name: string; weight: number }[];
  years: string[];
  media: string[];
  /** 分類できなかった既存タグ(適用時にそのまま保持する) */
  extras: SlotTag[];
  loras: LoraRef[];
}

const CHIP =
  "cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[11px] transition-colors";
const CHIP_OFF = "border-line text-muted hover:bg-s2";
const CHIP_ON = "border-accent bg-s3 text-fg";

function emptyStyleDraft(): StyleDraft {
  return { blend: [], years: [], media: [], extras: [], loras: [] };
}

// 現在の style スロットを起動時に分類する(M3b 設計 §StyleDesigner):
// seeds.year 一致 → years / seeds.media 一致 → media / weight 付き → blend(アーティスト扱い)/
// それ以外 → extras(適用時にそのまま保持する。分類できない既存タグの取りこぼしを防ぐ)
function classifyStyleSlot(tags: SlotTag[], seeds: StyleSeeds): Omit<StyleDraft, "loras"> {
  const blend: { name: string; weight: number }[] = [];
  const years: string[] = [];
  const media: string[] = [];
  const extras: SlotTag[] = [];
  for (const tag of tags) {
    if (seeds.year.includes(tag.name)) {
      years.push(tag.name);
    } else if (seeds.media.includes(tag.name)) {
      media.push(tag.name);
    } else if (tag.weight === undefined) {
      extras.push(tag);
    } else {
      blend.push({ name: tag.name, weight: tag.weight });
    }
  }
  return { blend, years, media, extras };
}

// 適用時の直列化順: ブレンド(重み付き) → 年代 → メディア → 未分類の既存タグ
function styleDraftToSlotTags(draft: StyleDraft): SlotTag[] {
  return [
    ...draft.blend.map((b) => ({ name: b.name, weight: b.weight })),
    ...draft.years.map((name) => ({ name })),
    ...draft.media.map((name) => ({ name })),
    ...draft.extras,
  ];
}

// 効き予測バッジ(M3 設計 §6): 閾値は seeds.bands 由来(ハードコード禁止)
function effectivenessBadge(postCount: number, bands: ArtistBands): string {
  if (postCount >= bands.strong) {
    return "◎ 画風把握済み";
  }
  if (postCount >= bands.moderate) {
    return "○ 機能する";
  }
  return "△ LoRA 推奨";
}

// 画風デザイナー(M3b 設計): アーティスト検索+効き予測バッジ・年代/メディアチップ・
// 重みブレンド・LoRA 登録/選択/トリガー投入から draft を合成し、style スロットへワンショット適用する
export function StyleDesigner({ onClose }: StyleDesignerProps) {
  const seedsQuery = useQuery(styleSeedsOptions());
  const lorasQuery = useQuery(lorasListOptions());
  const slots = useSlotStore((s) => s.slots);
  const storeLoras = useSlotStore((s) => s.loras);
  const replaceSlot = useSlotStore((s) => s.replaceSlot);
  const setLoras = useSlotStore((s) => s.setLoras);
  const addTag = useSlotStore((s) => s.addTag);

  const [draft, setDraft] = useState<StyleDraft | null>(null);
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebouncedValue(query, 300);
  const searchQuery = useQuery(tagSearchOptions(debouncedQuery, "artist"));

  const seeds = seedsQuery.data;

  // seeds 到着時に一度だけ現在の style スロットを分類してドラフトを初期化する
  useEffect(() => {
    if (seeds !== undefined && draft === null) {
      setDraft({ ...classifyStyleSlot(slots.style, seeds), loras: storeLoras });
    }
  }, [seeds, draft, slots.style, storeLoras]);

  // ローディング/エラー中も共通シェル(ヘッダ+✕)を出し、閉じる手段を常に確保する(ExpressionDesigner と同形)
  if (seeds === undefined || draft === null) {
    return (
      <div
        className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
        role="dialog"
        aria-label="画風デザイナー"
      >
        <div className="w-[420px] rounded-lg border border-line bg-s1">
          <header className="flex items-center justify-between border-b border-line px-4 py-2">
            <h2 className="text-sm font-bold">🎨 画風デザイナー</h2>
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
            {seedsQuery.isError ? "画風辞書を読み込めませんでした" : "読み込み中…"}
          </p>
        </div>
      </div>
    );
  }

  const blendNames = new Set(draft.blend.map((b) => b.name));

  const addToBlend = (name: string) => {
    if (blendNames.has(name)) {
      return;
    }
    setDraft({ ...draft, blend: [...draft.blend, { name, weight: 0.7 }] });
  };
  const updateBlendWeight = (name: string, weight: number) =>
    setDraft({
      ...draft,
      blend: draft.blend.map((b) => (b.name === name ? { ...b, weight } : b)),
    });
  const removeBlend = (name: string) =>
    setDraft({ ...draft, blend: draft.blend.filter((b) => b.name !== name) });

  const toggleYear = (name: string) =>
    setDraft({
      ...draft,
      years: draft.years.includes(name)
        ? draft.years.filter((y) => y !== name)
        : [...draft.years, name],
    });
  const toggleMedia = (name: string) =>
    setDraft({
      ...draft,
      media: draft.media.includes(name)
        ? draft.media.filter((m) => m !== name)
        : [...draft.media, name],
    });

  const addLora = (lora: Lora) => {
    if (draft.loras.some((l) => l.name === lora.name)) {
      return;
    }
    setDraft({
      ...draft,
      loras: [
        ...draft.loras,
        { name: lora.name, model_weight: lora.model_weight, clip_weight: lora.clip_weight },
      ],
    });
  };
  const updateLoraWeight = (name: string, field: "model_weight" | "clip_weight", value: number) =>
    setDraft({
      ...draft,
      loras: draft.loras.map((l) => (l.name === name ? { ...l, [field]: value } : l)),
    });
  const removeLora = (name: string) =>
    setDraft({ ...draft, loras: draft.loras.filter((l) => l.name !== name) });

  // トリガーワードをカンマ分解し character 軸へ投入する(キャラ系トリガーは先頭付近という
  // slot_order の配置規則を満たすため)
  const injectTrigger = (triggerWords: string) => {
    for (const word of triggerWords.split(",").map((w) => w.trim())) {
      if (word !== "") {
        addTag("character", word);
      }
    }
  };

  const previewTags = styleDraftToSlotTags(draft);

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="画風デザイナー"
    >
      <div className="grid h-[640px] w-[960px] max-w-[95vw] grid-rows-[auto_1fr_auto] rounded-lg border border-line bg-s1">
        <header className="flex items-center justify-between border-b border-line px-4 py-2">
          <h2 className="text-sm font-bold">🎨 画風デザイナー</h2>
          <button
            type="button"
            aria-label="閉じる"
            onClick={onClose}
            className="cursor-pointer text-muted hover:text-fg"
          >
            ✕
          </button>
        </header>
        <div className="grid min-h-0 grid-cols-[1fr_360px]">
          <div className="min-h-0 overflow-y-auto border-r border-line p-4">
            <ArtistSearchPane
              query={query}
              onQueryChange={setQuery}
              hits={searchQuery.data ?? []}
              bands={seeds.bands}
              blendNames={blendNames}
              onAdd={addToBlend}
            />
            <StyleChips
              label="年代タグ"
              options={seeds.year}
              active={draft.years}
              onToggle={toggleYear}
            />
            <StyleChips
              label="メディア・スタイルタグ"
              options={seeds.media}
              active={draft.media}
              onToggle={toggleMedia}
            />
          </div>
          <div className="min-h-0 overflow-y-auto p-4">
            <BlendList
              blend={draft.blend}
              onWeightChange={updateBlendWeight}
              onRemove={removeBlend}
            />
            <div className="mb-3 flex flex-wrap gap-1" data-testid="style-tags">
              {previewTags.map((tag) => (
                <span
                  key={tag.name}
                  className="rounded-lg border border-line bg-s2 px-2 py-1 font-mono text-xs"
                >
                  {tag.name}
                  {tag.weight !== undefined && <span className="text-accent">:{tag.weight}</span>}
                </span>
              ))}
            </div>
            <LoraPane
              registered={lorasQuery.data ?? []}
              selected={draft.loras}
              guards={seeds.guards}
              onAdd={addLora}
              onWeightChange={updateLoraWeight}
              onRemove={removeLora}
              onInjectTrigger={injectTrigger}
            />
          </div>
        </div>
        <footer className="flex justify-end gap-2 border-t border-line px-4 py-2">
          <button
            type="button"
            onClick={() => setDraft(emptyStyleDraft())}
            className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
          >
            リセット
          </button>
          <button
            type="button"
            onClick={() => {
              replaceSlot("style", styleDraftToSlotTags(draft));
              setLoras(draft.loras);
              onClose();
            }}
            className="cursor-pointer rounded border border-accent/60 bg-s2 px-3 py-1 text-xs text-fg hover:bg-s3"
          >
            画風スロットに適用
          </button>
        </footer>
      </div>
    </div>
  );
}

interface ArtistSearchPaneProps {
  query: string;
  onQueryChange: (value: string) => void;
  hits: TagHit[];
  bands: ArtistBands;
  blendNames: Set<string>;
  onAdd: (name: string) => void;
}

// アーティスト検索ペイン(axis: artist 固定)。行から「+ ブレンドへ」でブレンドへ追加する
function ArtistSearchPane({
  query,
  onQueryChange,
  hits,
  bands,
  blendNames,
  onAdd,
}: ArtistSearchPaneProps) {
  return (
    <div className="mb-4">
      <h3 className="mb-1.5 text-xs font-bold text-muted">アーティストタグ検索</h3>
      <input
        type="search"
        value={query}
        onChange={(e) => onQueryChange(e.target.value)}
        placeholder="作家名・画風で検索(例: watercolor, 厚塗り)"
        className="mb-2 w-full rounded-lg border border-line bg-s2 px-3 py-2 text-sm"
      />
      <table className="w-full text-xs">
        <thead>
          <tr className="text-left text-muted">
            <th className="pb-1 font-normal">タグ</th>
            <th className="pb-1 font-normal">post数</th>
            <th className="pb-1 font-normal">効き予測</th>
            <th className="pb-1 font-normal" />
          </tr>
        </thead>
        <tbody>
          {hits.map((hit) => (
            <tr key={hit.name} className="border-t border-line/50">
              <td className="py-1 font-mono">{hit.name}</td>
              <td className="py-1 font-mono text-muted">{formatPostCount(hit.post_count)}</td>
              <td className="py-1">{effectivenessBadge(hit.post_count, bands)}</td>
              <td className="py-1 text-right">
                <button
                  type="button"
                  aria-label={`${hit.name} を追加`}
                  disabled={blendNames.has(hit.name)}
                  onClick={() => onAdd(hit.name)}
                  className="cursor-pointer text-accent hover:underline disabled:cursor-default disabled:opacity-30 disabled:no-underline"
                >
                  + ブレンドへ
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

interface StyleChipsProps {
  label: string;
  options: string[];
  active: string[];
  onToggle: (name: string) => void;
}

// year/media 共用のトグルチップ(複数選択)
function StyleChips({ label, options, active, onToggle }: StyleChipsProps) {
  return (
    <div className="mb-4">
      <h3 className="mb-1.5 text-xs font-bold text-muted">{label}</h3>
      <div className="flex flex-wrap gap-1">
        {options.map((name) => (
          <button
            key={name}
            type="button"
            onClick={() => onToggle(name)}
            className={`${CHIP} ${active.includes(name) ? CHIP_ON : CHIP_OFF}`}
          >
            {name}
          </button>
        ))}
      </div>
    </div>
  );
}

interface BlendListProps {
  blend: { name: string; weight: number }[];
  onWeightChange: (name: string, weight: number) => void;
  onRemove: (name: string) => void;
}

// アーティストブレンド行: スライダー 0.1〜1.5(0.05刻み)+ 数値表示 + 削除
function BlendList({ blend, onWeightChange, onRemove }: BlendListProps) {
  return (
    <div className="mb-3 rounded-lg border border-line bg-bg p-3">
      <h3 className="mb-2 text-xs font-bold text-muted">アーティストブレンド({blend.length})</h3>
      {blend.length === 0 ? (
        <p className="text-xs text-muted/60">検索から追加してください</p>
      ) : (
        <div className="flex flex-col gap-2">
          {blend.map((b) => (
            <div key={b.name} className="grid grid-cols-[1fr_auto_auto_auto] items-center gap-2">
              <span className="truncate font-mono text-xs">{b.name}</span>
              <input
                type="range"
                min={0.1}
                max={1.5}
                step={0.05}
                value={b.weight}
                aria-label={`${b.name} の重み`}
                onChange={(e) => onWeightChange(b.name, Number(e.target.value))}
                className="w-24 cursor-pointer"
              />
              <span className="font-mono text-xs text-accent">{b.weight.toFixed(2)}</span>
              <button
                type="button"
                aria-label={`${b.name} を削除`}
                onClick={() => onRemove(b.name)}
                className="cursor-pointer text-xs text-muted hover:text-error"
              >
                ✕
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
