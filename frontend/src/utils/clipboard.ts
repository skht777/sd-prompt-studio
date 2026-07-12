export type CopyState = "idle" | "copied" | "failed";

// クリップボード未対応(非セキュアコンテキスト)や許可拒否でも例外を漏らさない
export async function copyText(text: string, set: (s: CopyState) => void): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    set("copied");
  } catch {
    set("failed");
  }
  setTimeout(() => set("idle"), 2000);
}

export function copyLabel(state: CopyState): string {
  return state === "copied"
    ? "コピーしました"
    : state === "failed"
      ? "コピーできませんでした"
      : "コピー";
}
