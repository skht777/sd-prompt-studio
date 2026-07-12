// ファイル保存基盤(m4-design §5): Blob + a[download]。zip 依存は導入しない。
// sdps/<axis>.txt のようなスラッシュ入りキーは保存時にフラット化する
// (sdps/ 配下への配置はエクスポート notes の手順案内に委ねる)

export function flattenFilename(name: string): string {
  return name.replaceAll("/", "_");
}

export function downloadFile(filename: string, content: string): void {
  const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = flattenFilename(filename);
  document.body.append(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

// 同一 tick の連続 a.click() はブラウザにブロックされ得るため間隔を置いて逐次実行する
export async function downloadAll(files: Record<string, string>, intervalMs = 150): Promise<void> {
  for (const [filename, content] of Object.entries(files)) {
    downloadFile(filename, content);
    await new Promise((resolve) => {
      setTimeout(resolve, intervalMs);
    });
  }
}
