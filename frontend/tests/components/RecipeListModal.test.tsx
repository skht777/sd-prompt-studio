import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RecipeListModal } from "../../src/components/RecipeListModal";
import { emptySlots, recipeSnapshot, useSlotStore } from "../../src/stores/slotStore";

const SUMMARIES = [
  {
    id: 1,
    name: "学園もの",
    model: "noobai-xl-vpred",
    memo: "制服セット",
    created_at: "2026-07-08T00:00:00Z",
    updated_at: "2026-07-08T00:00:00Z",
  },
];

const FULL_RECIPE = {
  ...SUMMARIES[0],
  slots: { expression: [{ name: "smile", weight: 0.8 }] },
  loras: [{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }],
};

const TEMPLATES = [
  {
    id: "portrait-closeup",
    label: "ポートレート(アップ)",
    description: "顔まわりを大きく見せる構図の初期値",
    target_preset: "illustrious-xl-v10",
    slots: { subject: [{ name: "1girl", ja: null, ja_source: null }] },
  },
];

function stubApi(onCall?: (url: string, init?: RequestInit) => void) {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      onCall?.(url, init);
      if (url === "/api/recipes/1" && (init?.method ?? "GET") === "GET") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(FULL_RECIPE) });
      }
      if (url === "/api/recipes/1" && init?.method === "DELETE") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(null) });
      }
      if (url === "/api/templates") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
    }),
  );
}

// テンプレ(同梱)のテスト専用スタブ: /api/templates のみ実データを返し、他は既存レシピと同様
function stubApiWithTemplates() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url === "/api/templates") {
        return Promise.resolve({ ok: true, json: () => Promise.resolve(TEMPLATES) });
      }
      return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
    }),
  );
}

function renderModal(onClose = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <RecipeListModal onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe("RecipeListModal", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: null,
      loras: [],
      recipeId: null,
      recipeName: null,
      recipeMemo: "",
      savedSnapshot: null,
    });
  });

  it("一覧を表示する", async () => {
    stubApi();
    renderModal();
    expect(await screen.findByText("学園もの")).toBeInTheDocument();
    expect(screen.getByText("制服セット")).toBeInTheDocument();
  });

  it("開くでモデル・スロット・lorasが読み込まれメタが記録される", async () => {
    stubApi();
    const onClose = vi.fn();
    renderModal(onClose);
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を開く" }));

    await waitFor(() => {
      expect(useSlotStore.getState().recipeId).toBe(1);
    });
    const s = useSlotStore.getState();
    expect(s.modelId).toBe("noobai-xl-vpred");
    expect(s.slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    expect(s.loras).toEqual([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
    expect(s.recipeName).toBe("学園もの");
    expect(s.recipeMemo).toBe("制服セット");
    // setLoras が markSaved より前に適用されているため、開いた直後は dirty にならない
    expect(recipeSnapshot(s.modelId, s.slots, s.loras)).toBe(s.savedSnapshot);
    expect(onClose).toHaveBeenCalled();
  });

  it("lorasが無い古いレシピを開くと空配列に補われる", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url === "/api/recipes/1" && (init?.method ?? "GET") === "GET") {
          const { loras: _loras, ...withoutLoras } = FULL_RECIPE;
          return Promise.resolve({ ok: true, json: () => Promise.resolve(withoutLoras) });
        }
        if (url === "/api/templates") {
          return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
      }),
    );
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を開く" }));

    await waitFor(() => {
      expect(useSlotStore.getState().recipeId).toBe(1);
    });
    expect(useSlotStore.getState().loras).toEqual([]);
  });

  it("削除でDELETEが送られる", async () => {
    const calls: [string, string][] = [];
    stubApi((url, init) => calls.push([url, init?.method ?? "GET"]));
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を削除" }));

    await waitFor(() => {
      expect(calls).toContainEqual(["/api/recipes/1", "DELETE"]);
    });
  });

  it("複製でduplicate APIが呼ばれる", async () => {
    const calls: [string, string][] = [];
    stubApi((url, init) => calls.push([url, init?.method ?? "GET"]));
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を複製" }));

    await waitFor(() => {
      expect(calls).toContainEqual(["/api/recipes/1/duplicate", "POST"]);
    });
  });

  it("操作失敗時に失敗表示をする", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url === "/api/recipes/1" && init?.method === "DELETE") {
          return Promise.resolve({ ok: false, status: 500, json: () => Promise.resolve({}) });
        }
        if (url === "/api/templates") {
          return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
      }),
    );
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を削除" }));

    expect(await screen.findByText("操作に失敗しました")).toBeInTheDocument();
  });

  it("pending中は該当行の開く/複製/削除ボタンがdisabledになる", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url === "/api/recipes/1" && (init?.method ?? "GET") === "GET") {
          // 解決しない Promise で pending 状態を固定する
          return new Promise(() => {});
        }
        if (url === "/api/templates") {
          return Promise.resolve({ ok: true, json: () => Promise.resolve([]) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(SUMMARIES) });
      }),
    );
    renderModal();
    await screen.findByText("学園もの");

    fireEvent.click(screen.getByRole("button", { name: "学園もの を開く" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "学園もの を開く" })).toBeDisabled();
    });
    expect(screen.getByRole("button", { name: "学園もの を複製" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "学園もの を削除" })).toBeDisabled();
  });

  it("テンプレセクションが表示され、開くとボード展開とプリセット切替が行われる", async () => {
    stubApiWithTemplates();
    renderModal();

    fireEvent.click(await screen.findByText("ポートレート(アップ)"));

    await waitFor(() => {
      const s = useSlotStore.getState();
      expect(s.modelId).toBe("illustrious-xl-v10");
      expect(s.slots.subject.map((t) => t.name)).toContain("1girl");
      // 未保存の新規扱い(markSaved しない)
      expect(s.recipeId ?? null).toBeNull();
    });
  });

  it("テンプレには削除・複製ボタンが出ない", async () => {
    stubApiWithTemplates();
    renderModal();

    const row = (await screen.findByText("ポートレート(アップ)")).closest("li");

    expect(row).not.toBeNull();
    expect(within(row as HTMLElement).queryByRole("button", { name: /削除/u })).toBeNull();
    expect(within(row as HTMLElement).queryByRole("button", { name: /複製/u })).toBeNull();
  });
});
