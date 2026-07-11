import { SLOT_LABELS } from "../../types/slots";
import { STARTER_AXES } from "../../types/starters";
import type { Starter, StarterAxis } from "../../types/starters";

interface StarterCardProps {
  starter: Starter;
  onApply: (starter: Starter) => void;
}

// 軸カラーのクラス名は動的生成(`text-ax-${axis}`)だと Tailwind が検出できないため、
// 静的な対応表を経由する(STARTER_AXES の 6 軸のみ。time_weather はトークン名が time)
const AXIS_TEXT: Record<StarterAxis, string> = {
  subject: "text-ax-subject",
  expression: "text-ax-expression",
  activity: "text-ax-activity",
  framing: "text-ax-framing",
  location: "text-ax-location",
  time_weather: "text-ax-time",
};

// 種カード 1 枚: 情景名 + 軸ラベル(日本語訳併記)+ 実タグ(等幅)。クリックで即適用
export function StarterCard({ starter, onApply }: StarterCardProps) {
  return (
    <button
      type="button"
      data-testid={`starter-card-${starter.id}`}
      onClick={() => onApply(starter)}
      className="cursor-pointer rounded-lg border border-line bg-s2 p-3 text-left hover:border-accent/60 hover:bg-s3"
    >
      <div className="mb-2 text-sm text-fg">
        {starter.icon} {starter.label}
      </div>
      <div className="space-y-0.5 text-xs text-muted">
        {STARTER_AXES.filter((axis) => (starter.slots[axis] ?? []).length > 0).map((axis) => (
          <div key={axis}>
            <span className={AXIS_TEXT[axis]}>{SLOT_LABELS[axis]}:</span>{" "}
            {(starter.slots[axis] ?? []).map((tag) => (
              <span key={tag.name} className="mr-1">
                {tag.ja ?? tag.name}
                {tag.ja_source === "machine" && (
                  <span className="ml-0.5 rounded border border-line px-0.5 text-[9px]">機</span>
                )}
              </span>
            ))}
          </div>
        ))}
      </div>
      <div className="mt-2 truncate font-mono text-[10px] text-muted/60">
        {STARTER_AXES.flatMap((axis) => (starter.slots[axis] ?? []).map((t) => t.name)).join(", ")}
      </div>
    </button>
  );
}
