import { useEffect, useRef } from "react";

interface StarterUndoToastProps {
  label: string;
  count: number;
  onUndo: () => void;
  onClose: () => void;
}

// 種の適用トースト: 「『◯◯』から N タグを追加 — 元に戻す」。8 秒で自動消滅
// - タイマーはマウント時に 1 回だけ張る(親の再レンダーで onClose の参照が変わっても
//   タイマーを張り直さない。onClose は ref 経由で常に最新を呼ぶ)
export function StarterUndoToast({ label, count, onUndo, onClose }: StarterUndoToastProps) {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const timer = setTimeout(() => onCloseRef.current(), 8000);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- マウント時 1 回のみ張る意図的な設計
  }, []);

  return (
    <div
      data-testid="starter-undo-toast"
      className="fixed bottom-4 left-1/2 z-30 flex -translate-x-1/2 items-center gap-3 rounded-lg border border-line bg-s2 px-4 py-2 text-xs text-fg shadow-lg"
    >
      <span>
        「{label}」から {count} タグを追加
      </span>
      <button type="button" onClick={onUndo} className="cursor-pointer text-accent hover:underline">
        元に戻す
      </button>
      <button type="button" onClick={onClose} className="cursor-pointer text-muted hover:text-fg">
        ✕
      </button>
    </div>
  );
}
