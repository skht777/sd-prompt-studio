import { useSlotStore } from "../stores/slotStore";
import { isSlotAxis } from "../types/slots";
import { warningKey } from "../types/validate";
import type { ComposeWarning, Severity } from "../types/validate";

interface WarningListProps {
  warnings: ComposeWarning[];
}

const SEVERITY_STYLES: Record<Severity, string> = {
  error: "border-error/50 text-error",
  warning: "border-warn/50 text-warn",
  info: "border-line text-muted",
};

const SEVERITY_LABELS: Record<Severity, string> = {
  error: "エラー",
  warning: "警告",
  info: "情報",
};

const FIX_BUTTON =
  "cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-fg hover:bg-s2";

// 警告リスト(M2 設計 §6): fix ボタンで slotStore に適用して再 compose を誘発する
// (結果をローカルで再計算しない)。「無視」はセッション内 dismiss(rule+target キー)
export function WarningList({ warnings }: WarningListProps) {
  const applyFix = useSlotStore((s) => s.applyFix);
  const removeTag = useSlotStore((s) => s.removeTag);
  const dismissed = useSlotStore((s) => s.dismissed);
  const dismissWarning = useSlotStore((s) => s.dismissWarning);

  const visible = warnings.filter((w) => !dismissed.includes(warningKey(w)));
  if (visible.length === 0) {
    return null;
  }
  return (
    <ul className="flex flex-col gap-1.5" data-testid="warning-list">
      {visible.map((w) => {
        const { fix } = w;
        return (
          <li
            key={warningKey(w)}
            className={`rounded border px-2 py-1.5 text-xs ${SEVERITY_STYLES[w.severity]}`}
          >
            <div className="flex items-start justify-between gap-2">
              <p>
                <span className="font-bold">{SEVERITY_LABELS[w.severity]}</span> {w.message}
              </p>
              <button
                type="button"
                aria-label={`${w.rule} を無視`}
                onClick={() => dismissWarning(warningKey(w))}
                className="cursor-pointer text-muted hover:text-fg"
              >
                ×
              </button>
            </div>
            {fix !== undefined && (
              <div className="mt-1 flex flex-wrap gap-1">
                {fix.action === "remove_tags" && (
                  <button type="button" onClick={() => applyFix(fix)} className={FIX_BUTTON}>
                    まとめて削除
                  </button>
                )}
                {fix.action === "replace_tag" && (
                  <button type="button" onClick={() => applyFix(fix)} className={FIX_BUTTON}>
                    「{fix.to.name}」に置換
                  </button>
                )}
                {fix.action === "choose_remove" &&
                  fix.options.map((o) => (
                    <button
                      key={`${o.axis}:${o.tag}`}
                      type="button"
                      onClick={() => {
                        if (isSlotAxis(o.axis)) {
                          removeTag(o.axis, o.tag);
                        }
                      }}
                      className={FIX_BUTTON}
                    >
                      「{o.tag}」を削除
                    </button>
                  ))}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}
