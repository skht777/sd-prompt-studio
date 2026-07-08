import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RecipeControls } from "../../src/components/RecipeControls";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const SAVED_RECIPE = {
  id: 1,
  name: "学園もの",
  model: "noobai-xl-vpred",
  memo: "",
  slots: { expression: [{ name: "smile" }] },
  loras: [],
  created_at: "2026-07-08T00:00:00Z",
  updated_at: "2026-07-08T00:00:00Z",
};

function renderControls() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <RecipeControls />
    </QueryClientProvider>,
  );
}

describe("RecipeControls", () => {
  beforeEach(() => {
    useSlotStore.setState({
      slots: emptySlots(),
      modelId: "noobai-xl-vpred",
      loras: [],
      recipeId: null,
      recipeName: null,
      recipeMemo: "",
      savedSnapshot: null,
    });
  });

  it("未保存の変更があると未保存インジケータを出す", () => {
    useSlotStore.getState().addTag("expression", "smile");
    renderControls();
    expect(screen.getByTestId("recipe-name")).toHaveTextContent("無題");
    expect(screen.getByTitle("未保存の変更")).toBeInTheDocument();
  });

  it("LoRAのみの新規ボードでも未保存インジケータを出す", () => {
    useSlotStore.getState().setLoras([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
    renderControls();
    expect(screen.getByTitle("未保存の変更")).toBeInTheDocument();
  });

  it("保存モーダルからPOSTしヘッダに名前が反映される", async () => {
    const fetchMock = vi.fn((_input: RequestInfo | URL, _init?: RequestInit) =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(SAVED_RECIPE) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("expression", "smile");
    renderControls();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    fireEvent.change(screen.getByLabelText("レシピ名"), { target: { value: "学園もの" } });
    fireEvent.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(useSlotStore.getState().recipeId).toBe(1);
    });
    expect(screen.getByTestId("recipe-name")).toHaveTextContent("学園もの");
    expect(screen.queryByTitle("未保存の変更")).not.toBeInTheDocument();
    // 空スロットは落として送る(compose payload と同じ規則)
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.slots).toEqual({ expression: [{ name: "smile" }] });
    expect(String(fetchMock.mock.calls[0][0])).toBe("/api/recipes");
  });

  it("保存bodyにlorasが含まれる", async () => {
    const fetchMock = vi.fn((_input: RequestInfo | URL, _init?: RequestInit) =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(SAVED_RECIPE) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().setLoras([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
    renderControls();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    fireEvent.change(screen.getByLabelText("レシピ名"), { target: { value: "学園もの" } });
    fireEvent.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalled();
    });
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.loras).toEqual([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
  });

  it("開いているレシピがあればPUTで上書きする", async () => {
    const fetchMock = vi.fn((_input: RequestInfo | URL, _init?: RequestInit) =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(SAVED_RECIPE) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().markSaved(1, "学園もの", "大事なメモ");
    renderControls();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    fireEvent.click(screen.getByRole("button", { name: "保存する" }));

    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalled();
    });
    expect(String(fetchMock.mock.calls[0][0])).toBe("/api/recipes/1");
    expect(fetchMock.mock.calls[0][1]?.method).toBe("PUT");
    // 開いているレシピの memo が初期値として引き継がれ、上書きで消えない
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.memo).toBe("大事なメモ");
  });

  it("名前が空のままでは保存できない", () => {
    renderControls();
    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(screen.getByRole("button", { name: "保存する" })).toBeDisabled();
  });
});
