import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { StarterPanel } from "../../../src/components/starter/StarterPanel";
import { useCatalogStore } from "../../../src/stores/catalogStore";
import { emptySlots, useSlotStore } from "../../../src/stores/slotStore";
import { useUiStore } from "../../../src/stores/uiStore";

const STARTERS = [
  {
    id: "quiet-afterschool",
    label: "静かな放課後",
    icon: "🌇",
    cluster: "indoor-calm",
    slots: {
      subject: [
        { name: "1girl", ja: null, ja_source: null },
        { name: "solo", ja: null, ja_source: null },
      ],
      location: [{ name: "classroom", ja: "教室", ja_source: "manual" }],
      time_weather: [{ name: "sunset", ja: "夕焼け", ja_source: "machine" }],
    },
  },
];

function renderPanel() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <StarterPanel />
    </QueryClientProvider>,
  );
}

describe("StarterPanel", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots() });
    useUiStore.setState({
      starterCollapsed: false,
      starterExpanded: false,
      starterPage: 0,
      importOpen: false,
      recipeListOpen: false,
      expressionDesignerOpen: false,
    });
    useCatalogStore.setState({ searchFocusRequested: false });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(STARTERS) }),
    );
  });

  it("空ボードでは種カードのパネルを表示する", async () => {
    renderPanel();
    expect(await screen.findByTestId("starter-panel")).toBeTruthy();
    expect(screen.getByTestId("starter-card-quiet-afterschool")).toBeTruthy();
    // 機械翻訳には機バッジ
    expect(screen.getByText("機")).toBeTruthy();
  });

  it("カードをクリックすると空軸に投入されUndoトーストが出る", async () => {
    renderPanel();
    fireEvent.click(await screen.findByTestId("starter-card-quiet-afterschool"));
    const s = useSlotStore.getState();
    expect(s.slots.location).toEqual([{ name: "classroom" }]);
    expect(screen.getByTestId("starter-undo-toast").textContent).toContain("静かな放課後");
    expect(screen.getByTestId("starter-undo-toast").textContent).toContain("4 タグ");
  });

  it("元に戻すで適用分が消える", async () => {
    renderPanel();
    fireEvent.click(await screen.findByTestId("starter-card-quiet-afterschool"));
    fireEvent.click(screen.getByRole("button", { name: "元に戻す" }));
    expect(useSlotStore.getState().slots.location).toEqual([]);
  });

  it("タグが入ると縮退バーになりクリックで再展開する", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), character: [{ name: "hatsune miku" }] },
    });
    renderPanel();
    const bar = await screen.findByTestId("starter-bar");
    fireEvent.click(bar);
    expect(await screen.findByTestId("starter-panel")).toBeTruthy();
  });

  it("補助導線が対応するモーダルとフォーカスを予約する", async () => {
    renderPanel();
    await screen.findByTestId("starter-panel");
    fireEvent.click(screen.getByRole("button", { name: "🎭 気分から" }));
    expect(useUiStore.getState().expressionDesignerOpen).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "🔍 キャラから" }));
    expect(useCatalogStore.getState().searchFocusRequested).toBe(true);
  });

  it("手動で畳んでも全タグ削除で空ボードに戻るとパネルが再表示される", async () => {
    // 非空ボード+手動畳み → 全タグ削除(空ボード回帰)で手動フラグがリセットされる(spec §2.3)
    useSlotStore.setState({
      slots: { ...emptySlots(), character: [{ name: "hatsune miku" }] },
    });
    useUiStore.setState({ starterCollapsed: true });
    renderPanel();
    await screen.findByTestId("starter-bar");
    useSlotStore.setState({ slots: emptySlots() });
    expect(await screen.findByTestId("starter-panel")).toBeTruthy();
  });
});
