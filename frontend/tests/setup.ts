import "@testing-library/jest-dom/vitest";

// jsdom はレイアウト計算を行わないため offsetWidth/offsetHeight は常に 0 を返す。
// @tanstack/react-virtual は初回描画時に実測値で scrollRect を上書きするため、
// initialRect を渡していても実測値が 0 だと仮想行が一切描画されない。
// テスト環境でも仮想リストの行が描画されるよう固定サイズを返すよう差し替える。
Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
  configurable: true,
  value: 290,
});
Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
  configurable: true,
  value: 600,
});
