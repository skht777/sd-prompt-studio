import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";
import { RecipeControls } from "./components/RecipeControls";
import { healthQueryOptions } from "./hooks/api/health";
import { modelPresetsOptions } from "./hooks/api/presets";
import BuilderPage from "./pages/BuilderPage";
import { useSlotStore } from "./stores/slotStore";
import { OUTPUT_PROFILES } from "./types/validate";
import type { OutputProfile } from "./types/validate";

export function App() {
  const health = useQuery(healthQueryOptions());
  const presets = useQuery(modelPresetsOptions());
  const modelId = useSlotStore((s) => s.modelId);
  const setModel = useSlotStore((s) => s.setModel);
  const profile = useSlotStore((s) => s.profile);
  const setProfile = useSlotStore((s) => s.setProfile);

  // 初回ロード時に一覧先頭(ファイル名昇順)を既定選択する
  useEffect(() => {
    if (modelId === null && presets.data !== undefined && presets.data.length > 0) {
      setModel(presets.data[0].id);
    }
  }, [modelId, presets.data, setModel]);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center gap-4 border-b border-line bg-s1 px-5 py-3">
        <h1 className="text-sm font-bold">
          sd-<em className="text-accent not-italic">prompt</em>-studio
        </h1>
        <label className="flex items-center gap-1.5 text-xs text-muted">
          モデル:
          <select
            aria-label="モデル"
            value={modelId ?? ""}
            onChange={(e) => setModel(e.target.value)}
            className="cursor-pointer rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          >
            {(presets.data ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex items-center gap-1.5 text-xs text-muted">
          出力先:
          <select
            aria-label="出力先"
            value={profile}
            onChange={(e) => setProfile(e.target.value as OutputProfile)}
            className="cursor-pointer rounded border border-line bg-s2 px-2 py-1 text-xs text-fg"
          >
            {OUTPUT_PROFILES.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </select>
        </label>
        <RecipeControls />
        <span className="ml-auto text-xs text-muted" data-testid="backend-status">
          backend:{" "}
          {health.isSuccess ? (
            <span className="text-ok">ok (v{health.data.version})</span>
          ) : health.isError ? (
            <span className="text-error">未接続</span>
          ) : (
            "確認中…"
          )}
        </span>
      </header>
      <BuilderPage />
    </div>
  );
}
