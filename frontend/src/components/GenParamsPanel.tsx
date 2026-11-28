import type { ModelPreset } from "../types/presets";

interface GenParamsPanelProps {
  preset: ModelPreset;
}

// 推奨生成パラメータ(プレビューペイン下部。M2 設計 §4): 選択中モデルプリセットの
// CFG / Steps / サンプラー / 補足を 2 列で示す。補足が空なら「—」を出す
export function GenParamsPanel({ preset }: GenParamsPanelProps) {
  return (
    <div>
      <h2 className="mb-1.5 text-xs font-bold text-muted">推奨生成パラメータ({preset.name})</h2>
      <div className="grid grid-cols-2 gap-1.5 text-xs">
        <div className="rounded border border-line bg-s2 px-2 py-1">
          CFG {preset.gen_params.cfg}
        </div>
        <div className="rounded border border-line bg-s2 px-2 py-1">
          Steps {preset.gen_params.steps}
        </div>
        <div className="rounded border border-line bg-s2 px-2 py-1">
          {preset.gen_params.sampler}
        </div>
        <div className="truncate rounded border border-line bg-s2 px-2 py-1">
          {preset.gen_params.notes === "" ? "—" : preset.gen_params.notes}
        </div>
      </div>
    </div>
  );
}
