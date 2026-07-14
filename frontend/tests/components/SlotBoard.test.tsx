import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SlotBoard } from "../../src/components/SlotBoard";
import { useCatalogStore } from "../../src/stores/catalogStore";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

function json(body: unknown) {
  return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
}

function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/presets/models")) {
        return json([
          {
            id: "illustrious-xl-v01",
            arch: "illustrious",
            name: "Illustrious XL v0.1",
            slot_order: [],
            quality_tags: "masterpiece",
            quality_position: "tail",
            negative_preset: "lowres",
            year_tags: [],
            gen_params: { cfg: "4-6", steps: "25-30", sampler: "Euler a", notes: "" },
            emphasis_policy: "conservative",
            tag_format: "danbooru",
          },
        ]);
      }
      if (url.includes("/api/seeds/slots")) {
        return json({ subject: ["1girl", "solo"], rating: ["general", "explicit"] });
      }
      // タグ詳細ポップオーバー(TagInfoPopover)向け: /api/tags/{name} は DETAIL を返す
      if (url.includes("/api/tags/")) {
        return json({
          name: "school uniform",
          ja: "学校制服",
          ja_source: "manual",
          axis: "attire",
          category: 0,
          post_count: 832_265,
          aliases: [],
          groups: [],
        });
      }
      // StarterPanel(SlotBoard 常設)向け: このテストでは種の表示自体は検証対象外
      if (url.includes("/api/starters")) {
        return json([]);
      }
      if (url.includes("/api/suggest")) {
        // ✨展開テストのため 4 件(通常表示 3 件との差分を観測できる数)
        return json([
          {
            name: "school uniform",
            ja: null,
            ja_source: null,
            post_count: 832_265,
            pmi: 4.2,
            count: 800,
            matched: 1,
          },
          {
            name: "serafuku",
            ja: null,
            ja_source: null,
            post_count: 300_000,
            pmi: 3.9,
            count: 150,
            matched: 1,
          },
          {
            name: "pleated skirt",
            ja: null,
            ja_source: null,
            post_count: 650_000,
            pmi: 4.8,
            count: 700,
            matched: 1,
          },
          {
            name: "apron",
            ja: null,
            ja_source: null,
            post_count: 200_000,
            pmi: 2,
            count: 90,
            matched: 1,
          },
        ]);
      }
      if (url.includes("/api/seeds/expressions")) {
        return json({ presets: [], groups: [], links: [], guards: { max_tags: 5 } });
      }
      // SuggestRow の定番縮退向け: このテストでは定番の表示自体は検証対象外のため空配列で縮退させる
      if (url.includes("/api/defaults")) {
        return json([]);
      }
      return json({});
    }),
  );
}

function renderBoard() {
  stubApi();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <SlotBoard />
    </QueryClientProvider>,
  );
}

describe("SlotBoard", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null });
    useCatalogStore.setState({ query: "", axis: null, expandedGroups: [], scrollTarget: null });
  });

  it("15スロットのセクションを固定表示する", async () => {
    renderBoard();
    expect(await screen.findByTestId("slot-quality")).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 3 })).toHaveLength(15);
  });

  it("subjectのシードチップをトグル投入できる", async () => {
    renderBoard();
    const chip = await screen.findByRole("button", { name: "1girl を追加" });
    fireEvent.click(chip);
    expect(useSlotStore.getState().slots.subject.map((t) => t.name)).toEqual(["1girl"]);
    fireEvent.click(screen.getByRole("button", { name: "1girl を外す" }));
    expect(useSlotStore.getState().slots.subject).toHaveLength(0);
  });

  it("ratingは単一選択で置き換わる", async () => {
    renderBoard();
    fireEvent.click(await screen.findByRole("button", { name: "general を追加" }));
    fireEvent.click(screen.getByRole("button", { name: "explicit を追加" }));
    expect(useSlotStore.getState().slots.rating.map((t) => t.name)).toEqual(["explicit"]);
  });

  it("品質セクションは選択プリセットの品質タグを読取専用表示する", async () => {
    useSlotStore.getState().setModel("illustrious-xl-v01");
    renderBoard();
    expect(await screen.findByText("masterpiece")).toBeInTheDocument();
    // 品質チップに削除ボタンは無い
    expect(screen.queryByRole("button", { name: "masterpiece を削除" })).toBeNull();
  });

  it("negative入力でEnter追加できる", async () => {
    renderBoard();
    const input = await screen.findByPlaceholderText("ネガティブタグを追加(Enter)");
    fireEvent.change(input, { target: { value: "extra fingers" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useSlotStore.getState().slots.negative.map((t) => t.name)).toEqual(["extra fingers"]);
  });

  it("IME変換中のEnterではnegativeに追加しない", async () => {
    renderBoard();
    const input = await screen.findByPlaceholderText("ネガティブタグを追加(Enter)");
    fireEvent.change(input, { target: { value: "ぼかし" } });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    expect(useSlotStore.getState().slots.negative).toHaveLength(0);
  });

  it("チップの削除ボタンでタグを外せる", async () => {
    useSlotStore.getState().addTag("attire", "school uniform");
    renderBoard();
    fireEvent.click(await screen.findByRole("button", { name: "school uniform を削除" }));
    expect(useSlotStore.getState().slots.attire).toHaveLength(0);
  });

  it("表情デザイナー起動ボタンはexpression軸のみに出る", async () => {
    renderBoard();
    const expressionSection = within(await screen.findByTestId("slot-expression"));
    expect(
      expressionSection.getByRole("button", { name: "🎭 表情デザイナー" }),
    ).toBeInTheDocument();

    const subjectSection = within(screen.getByTestId("slot-subject"));
    expect(subjectSection.queryByRole("button", { name: "🎭 表情デザイナー" })).toBeNull();
  });

  it("画風デザイナー起動ボタンはstyle軸のみに出る", async () => {
    renderBoard();
    // 軸チップ「画風」(SLOT_LABELS.style見出し)との衝突防止のため、
    // 各セクションのボタンクエリはコンテナスコープに限定する(Global Constraints #6)
    const styleSection = within(await screen.findByTestId("slot-style"));
    expect(styleSection.getByRole("button", { name: "🎨 画風デザイナー" })).toBeInTheDocument();

    const subjectSection = within(screen.getByTestId("slot-subject"));
    expect(subjectSection.queryByRole("button", { name: "🎨 画風デザイナー" })).toBeNull();
  });

  it("上下ボタンで並び替えでき境界はdisabled", async () => {
    useSlotStore.getState().addTag("attire", "a");
    useSlotStore.getState().addTag("attire", "b");
    renderBoard();

    expect(await screen.findByRole("button", { name: "a を上へ" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "b を下へ" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "b を上へ" }));
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual(["b", "a"]);
  });

  it("コンテンツ軸のヘッダの探すでカタログがその軸のブラウズになる", async () => {
    // 既存ヘルパ
    renderBoard();

    fireEvent.click(screen.getByRole("button", { name: "容姿 をブラウズ" }));

    const s = useCatalogStore.getState();
    expect(s.query).toBe("");
    expect(s.axis).toBe("appearance");
  });

  it("チップのⓘでタグ詳細ポップオーバーが開く", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), attire: [{ name: "school uniform" }] },
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: () =>
          Promise.resolve({
            name: "school uniform",
            ja: "学校制服",
            ja_source: "manual",
            axis: "attire",
            category: 0,
            post_count: 832_265,
            aliases: [],
            groups: [],
          }),
      }),
    );
    renderBoard();

    fireEvent.click(screen.getByRole("button", { name: "school uniform の詳細" }));

    expect(await screen.findByText(/学校制服/u)).toBeInTheDocument();
  });

  it("ⓘで開いたタグを削除して同名タグを再追加してもポップオーバーが再表示されない", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), attire: [{ name: "school uniform" }] },
    });
    renderBoard();

    fireEvent.click(await screen.findByRole("button", { name: "school uniform の詳細" }));
    expect(await screen.findByText(/学校制服/u)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "school uniform を削除" }));
    expect(useSlotStore.getState().slots.attire).toHaveLength(0);

    act(() => {
      useSlotStore.getState().addTag("attire", "school uniform");
    });
    expect(
      await screen.findByRole("button", { name: "school uniform の詳細" }),
    ).toBeInTheDocument();
    expect(screen.queryByText(/学校制服/u)).not.toBeInTheDocument();
  });

  it("重みポップオーバーを開いたタグを削除して同名タグを再追加してもポップオーバーが再表示されない", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), attire: [{ name: "school uniform" }] },
    });
    renderBoard();

    fireEvent.click(await screen.findByRole("button", { name: "school uniform の重みを編集" }));
    expect(screen.getByRole("slider")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "school uniform を削除" }));
    expect(useSlotStore.getState().slots.attire).toHaveLength(0);

    act(() => {
      useSlotStore.getState().addTag("attire", "school uniform");
    });
    expect(
      await screen.findByRole("button", { name: "school uniform の重みを編集" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("slider")).not.toBeInTheDocument();
  });

  it("タグを置くとサジェスト対象軸に候補行が出て採用できる", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), location: [{ name: "classroom" }] },
    });
    renderBoard();

    const row = await screen.findByTestId("suggest-row-attire", undefined, { timeout: 3000 });
    fireEvent.click(
      within(row).getByRole("button", { name: "school uniform をサジェストから追加" }),
    );
    expect(useSlotStore.getState().slots.attire.map((t) => t.name)).toEqual(["school uniform"]);
  });

  it("空ボードではサジェスト行を出さない", async () => {
    renderBoard();
    await screen.findByTestId("slot-quality");
    expect(screen.queryByTestId("suggest-row-attire")).toBeNull();
  });

  it("subjectとratingの見出しに✨サジェストは出ない", async () => {
    renderBoard();
    const subject = within(await screen.findByTestId("slot-subject"));
    expect(subject.queryByRole("button", { name: /サジェストを展開/u })).toBeNull();
    const rating = within(screen.getByTestId("slot-rating"));
    expect(rating.queryByRole("button", { name: /サジェストを展開/u })).toBeNull();
    const attire = within(screen.getByTestId("slot-attire"));
    expect(attire.getByRole("button", { name: "服装 のサジェストを展開" })).toBeInTheDocument();
  });

  it("✨クリックで展開し再クリックで3件に戻る", async () => {
    useSlotStore.setState({
      slots: { ...emptySlots(), location: [{ name: "classroom" }] },
    });
    renderBoard();
    const row = await screen.findByTestId("suggest-row-attire", undefined, { timeout: 3000 });
    expect(within(row).getAllByRole("button")).toHaveLength(3);

    fireEvent.click(screen.getByRole("button", { name: "服装 のサジェストを展開" }));
    expect(within(row).getAllByRole("button")).toHaveLength(4);

    fireEvent.click(screen.getByRole("button", { name: "服装 のサジェストを展開" }));
    expect(within(row).getAllByRole("button")).toHaveLength(3);
  });
});
