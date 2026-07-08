// ExpressionDesigner のケース:
// - プリセット選択で構成中タグ(designer-tags)へ反映
// - パーツ選択は同グループ択一・再クリックで解除
// - 連動サジェスト採用で extras に追加され提案チップが消える
// - 上限超過でガードカード(designer-guards)が出る
// - 適用で slots.expression が toSlotTags 相当に置換され onClose が呼ばれる
// - 既存スロットを開くと構成中タグに読み込まれる(draftFromSlot)
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ExpressionDesigner } from "../../src/components/ExpressionDesigner";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";
import type { ExpressionSeeds } from "../../src/types/expressions";

const SEEDS: ExpressionSeeds = {
  presets: [
    {
      id: "joy",
      emotion: "喜",
      label: "喜び",
      intensity: 2,
      tags: ["smile", "happy", "open mouth", "sparkling eyes"],
    },
  ],
  groups: [
    { id: "eyes", label: "目", tags: ["wide-eyed", "closed eyes"] },
    { id: "cheeks", label: "頬", tags: ["blush", "tears"] },
    { id: "hands", label: "手", tags: ["hand on own face"] },
  ],
  links: [{ trigger: "smile", tags: ["tareme", "blush"], reason: "目・頬の連動" }],
  guards: { max_tags: 5, incoherent_pairs: [["wide-eyed", "open mouth"]] },
};

function stubSeeds() {
  vi.stubGlobal(
    "fetch",
    vi.fn(() => Promise.resolve({ ok: true, json: () => Promise.resolve(SEEDS) })),
  );
}

function renderDesigner(onClose = () => {}) {
  stubSeeds();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ExpressionDesigner onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe("ExpressionDesigner", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null });
  });

  it("プリセット選択で構成中タグに反映される", async () => {
    renderDesigner();
    fireEvent.click(await screen.findByRole("button", { name: /喜び/u }));
    const tags = within(screen.getByTestId("designer-tags"));
    expect(tags.getByText("smile")).toBeInTheDocument();
    expect(tags.getByText("happy")).toBeInTheDocument();
  });

  it("パーツ選択のトグル(同グループ択一・再クリックで解除)", async () => {
    renderDesigner();
    const eyesGroup = within(await screen.findByTestId("part-group-eyes"));
    const tags = within(screen.getByTestId("designer-tags"));

    fireEvent.click(eyesGroup.getByRole("button", { name: "wide-eyed" }));
    expect(tags.getByText("wide-eyed")).toBeInTheDocument();

    // 同グループ内の別タグを選ぶと置き換わる(択一)
    fireEvent.click(eyesGroup.getByRole("button", { name: "closed eyes" }));
    expect(tags.getByText("closed eyes")).toBeInTheDocument();
    expect(tags.queryByText("wide-eyed")).toBeNull();

    // 同じタグを再クリックすると解除される
    fireEvent.click(eyesGroup.getByRole("button", { name: "closed eyes" }));
    expect(tags.queryByText("closed eyes")).toBeNull();
  });

  it("連動サジェストの採用でextrasに追加されチップが提案から消える", async () => {
    renderDesigner();
    fireEvent.click(await screen.findByRole("button", { name: /喜び/u }));

    const suggestion = screen.getByRole("button", { name: "+ tareme" });
    fireEvent.click(suggestion);

    expect(within(screen.getByTestId("designer-tags")).getByText("tareme")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "+ tareme" })).toBeNull();
  });

  it("6個超のプリセット+パーツ構成でdesigner-guardsに上限メッセージが出る", async () => {
    renderDesigner();
    fireEvent.click(await screen.findByRole("button", { name: /喜び/u }));
    fireEvent.click(
      within(screen.getByTestId("part-group-eyes")).getByRole("button", { name: "closed eyes" }),
    );
    fireEvent.click(
      within(screen.getByTestId("part-group-cheeks")).getByRole("button", { name: "blush" }),
    );
    fireEvent.click(
      within(screen.getByTestId("part-group-hands")).getByRole("button", {
        name: "hand on own face",
      }),
    );

    const guards = within(screen.getByTestId("designer-guards"));
    expect(guards.getByText(/7 個あります/u)).toBeInTheDocument();
    expect(guards.getByText(/5 個を超える/u)).toBeInTheDocument();
  });

  it("適用でslots.expressionがtoSlotTagsの結果に置換されonCloseが呼ばれる(強度0.8)", async () => {
    const onClose = vi.fn();
    renderDesigner(onClose);
    fireEvent.click(await screen.findByRole("button", { name: /喜び/u }));
    fireEvent.change(screen.getByRole("slider"), { target: { value: "0.8" } });

    fireEvent.click(screen.getByRole("button", { name: "表情スロットに適用" }));

    expect(onClose).toHaveBeenCalledOnce();
    expect(useSlotStore.getState().slots.expression).toEqual([
      { name: "smile", weight: 0.8 },
      { name: "happy", weight: 0.8 },
      { name: "open mouth", weight: 0.8 },
      { name: "sparkling eyes", weight: 0.8 },
    ]);
  });

  it("既存スロット(タグ2個・weight0.7)を開くと構成中タグに読み込まれる", async () => {
    useSlotStore.setState({
      slots: {
        ...emptySlots(),
        expression: [
          { name: "smile", weight: 0.7 },
          { name: "blush", weight: 0.7 },
        ],
      },
      modelId: null,
    });
    renderDesigner();

    const tags = within(await screen.findByTestId("designer-tags"));
    expect(tags.getByText("smile")).toBeInTheDocument();
    expect(tags.getByText("blush")).toBeInTheDocument();
  });
});
