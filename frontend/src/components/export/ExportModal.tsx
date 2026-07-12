import { useState } from "react";
import type { ExportFormat, ExportResult } from "../../hooks/api/export";
import type { CopyState } from "../../utils/clipboard";
import { copyLabel, copyText } from "../../utils/clipboard";
import { downloadAll, downloadFile } from "../../utils/download";

interface ExportModalProps {
  result: ExportResult;
  format: ExportFormat;
  onClose: () => void;
}

// エクスポート結果モーダル(m4-design §5): ファイル一覧+個別保存(主導線)+すべて保存+notes。
// text 形式はコピー併設。sdps/x.txt は保存時に sdps_x.txt へフラット化される(utils/download)
export function ExportModal({ result, format, onClose }: ExportModalProps) {
  const [copyState, setCopyState] = useState<CopyState>("idle");
  const files = Object.entries(result.files);

  return (
    <div
      className="fixed inset-0 z-20 flex items-center justify-center bg-black/50"
      role="dialog"
      aria-label="エクスポート結果"
    >
      <div className="max-h-[70vh] w-[560px] max-w-[90vw] overflow-y-auto rounded-lg border border-line bg-s1 p-4">
        <div className="mb-2 flex items-center justify-between">
          <h2 className="text-sm font-bold">エクスポート結果</h2>
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded border border-line px-2 py-0.5 text-xs text-muted hover:bg-s2"
          >
            閉じる
          </button>
        </div>
        {result.notes.length > 0 && (
          <ul className="mb-2 flex flex-col gap-1 text-xs text-muted">
            {result.notes.map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        )}
        <ul className="flex flex-col gap-1.5">
          {files.map(([filename, content]) => (
            <li
              key={filename}
              className="flex items-center gap-2 rounded border border-line bg-s2 px-2 py-1.5 text-xs"
            >
              <span className="min-w-0 flex-1 truncate font-mono">{filename}</span>
              {format === "text" && (
                <button
                  type="button"
                  onClick={() => copyText(content, setCopyState)}
                  className="cursor-pointer rounded border border-line px-2 py-0.5 text-muted hover:bg-s3"
                >
                  {copyLabel(copyState)}
                </button>
              )}
              <button
                type="button"
                aria-label={`${filename} を保存`}
                onClick={() => downloadFile(filename, content)}
                className="cursor-pointer rounded border border-accent/60 px-2 py-0.5 text-fg hover:bg-s3"
              >
                保存
              </button>
            </li>
          ))}
        </ul>
        {files.length > 1 && (
          <div className="mt-3 flex justify-end">
            <button
              type="button"
              onClick={() => void downloadAll(result.files)}
              className="cursor-pointer rounded border border-line px-3 py-1 text-xs text-muted hover:bg-s2"
            >
              すべて保存
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
