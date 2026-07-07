// post数の表示用フォーマット(カタログUIのタグ行で使用)
const MILLION = 1e6;
const THOUSAND = 1e3;

export function formatPostCount(count: number): string {
  if (count >= MILLION) {
    return `${(count / MILLION).toFixed(1)}M`;
  }
  if (count >= THOUSAND) {
    return `${(count / THOUSAND).toFixed(1)}K`;
  }
  return String(count);
}
