import type React from "react";
import type { ComposeResult } from "../hooks/api/compose";

interface BudgetBarProps {
  perTag: ComposeResult["tokens"]["per_tag"];
  total: number;
}

// スロット軸 → 軸カラートークン(index.css の --color-ax-*。命名差分に注意:
// nsfw_act→ax-nsfw / time_weather→ax-time。other はトークンが無いため s3)
const AXIS_BAR: Record<string, string> = {
  subject: "bg-ax-subject",
  character: "bg-ax-character",
  rating: "bg-ax-rating",
  appearance: "bg-ax-appearance",
  expression: "bg-ax-expression",
  attire: "bg-ax-attire",
  activity: "bg-ax-activity",
  nsfw_act: "bg-ax-nsfw",
  framing: "bg-ax-framing",
  location: "bg-ax-location",
  time_weather: "bg-ax-time",
  style: "bg-ax-style",
  quality: "bg-ax-quality",
};

const DOMAIN = 150;

// トークンバジェットバー(M3 設計 §8): per_tag(prefix 差分コスト)をスロット別色で
// 0–150 に積み上げ、75/150 のチャンク境界マーカーを重ねる。150 超過分は右端で切れる
export function BudgetBar({ perTag, total }: BudgetBarProps) {
  return (
    <div className="relative h-3 overflow-hidden rounded bg-s2" data-testid="budget-bar">
      <div className="flex h-full">
        {
          perTag.reduce<{ offset: number; nodes: React.ReactNode[] }>(
            (acc, p) => {
              acc.offset += p.count;
              acc.nodes.push(
                <div
                  // 累積オフセットで key を一意化する(quality_position=both では quality タグが 2 回現れる)
                  key={`${p.axis}-${p.tag}-${acc.offset}`}
                  title={`${p.tag}(${p.axis}) ${p.count}`}
                  className={AXIS_BAR[p.axis] ?? "bg-s3"}
                  // 幅はトークン数由来のランタイム計算値(frontend-react.md の inline 許容例外)
                  style={{ width: `${(Math.min(p.count, DOMAIN) / DOMAIN) * 100}%` }}
                />,
              );
              return acc;
            },
            { offset: 0, nodes: [] },
          ).nodes
        }
      </div>
      <div className="absolute inset-y-0 left-1/2 w-px bg-fg/40" title="75" />
      {total > DOMAIN && (
        <div className="absolute inset-y-0 right-0 w-1 bg-error" title="150 超過" />
      )}
    </div>
  );
}
