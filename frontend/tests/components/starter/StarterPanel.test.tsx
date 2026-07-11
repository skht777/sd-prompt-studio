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
    // 手動展開後に種を適用すると、手動展開フラグが下りて自動的に縮退へ戻る(spec §2.3)
    fireEvent.click(screen.getByTestId("starter-card-quiet-afterschool"));
    expect(useUiStore.getState().starterExpanded).toBe(false);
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

  it("適用で対象6軸が全て埋まってもUndoトーストが出て戻せる", async () => {
    // quiet-afterschool(3軸)では6軸に届かないため、専用の5軸種(subject/expression/
    // framing/location/time_weather)を用意し、activity は事前に1タグ埋めておく
    const FULL_AXES_STARTER = {
      id: "full-axes-test",
      label: "全軸テスト",
      icon: "🧪",
      cluster: "test",
      slots: {
        subject: [{ name: "1girl", ja: null, ja_source: null }],
        expression: [{ name: "smile", ja: "笑顔", ja_source: "manual" }],
        framing: [{ name: "upper body", ja: null, ja_source: null }],
        location: [{ name: "classroom", ja: "教室", ja_source: "manual" }],
        time_weather: [{ name: "sunset", ja: "夕焼け", ja_source: "machine" }],
      },
    };
    useSlotStore.setState({
      slots: { ...emptySlots(), activity: [{ name: "sitting" }] },
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve([FULL_AXES_STARTER]) }),
    );
    renderPanel();
    // 非空ボードなのでバー表示 → 展開 → 種を適用
    fireEvent.click(await screen.findByTestId("starter-bar"));
    fireEvent.click(await screen.findByTestId("starter-card-full-axes-test"));
    // 対象6軸が全て埋まりパネル/バーは消える(hidden)
    expect(screen.queryByTestId("starter-panel")).toBeNull();
    expect(screen.queryByTestId("starter-bar")).toBeNull();
    // それでもUndoトーストは表示され、元に戻すで適用分が消える
    const toast = await screen.findByTestId("starter-undo-toast");
    expect(toast.textContent).toContain("全軸テスト");
    expect(toast.textContent).toContain("5 タグ");
    fireEvent.click(screen.getByRole("button", { name: "元に戻す" }));
    expect(useSlotStore.getState().slots.subject).toEqual([]);
    expect(useSlotStore.getState().slots.expression).toEqual([]);
    expect(useSlotStore.getState().slots.framing).toEqual([]);
    expect(useSlotStore.getState().slots.location).toEqual([]);
    expect(useSlotStore.getState().slots.time_weather).toEqual([]);
    // activity は種が触っていないので残る
    expect(useSlotStore.getState().slots.activity).toEqual([{ name: "sitting" }]);
  });
});
