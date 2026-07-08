import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ImportModal } from "../../src/components/ImportModal";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const DECOMPOSE_RESULT = {
  slots: {
    subject: [{ name: "1girl" }],
    expression: [{ name: "smile", weight: 0.8 }],
  },
  notes: ["品質タグを除去しました(プリセットが自動付与): masterpiece"],
  warnings: [
    {
      rule: "escape",
      severity: "warning",
      message:
        "未エスケープの括弧をタグ名として解釈しました: watercolor (medium)(\\( エスケープを推奨)",
      targets: [{ axis: "other", tag: "watercolor (medium)" }],
    },
  ],
};

function renderModal(onClose = () => {}) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ImportModal onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe("ImportModal", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: "noobai-xl-vpred" });
  });

  it("取り込みでdecompose結果をスロットへ一括反映しnotesを表示する", async () => {
    const fetchMock = vi.fn((_input: RequestInfo | URL, _init?: RequestInit) =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(DECOMPOSE_RESULT) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().addTag("attire", "old tag");
    renderModal();

    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "masterpiece, 1girl, (smile:0.8)" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));

    expect(await screen.findByText("スロットへ反映しました")).toBeInTheDocument();
    expect(screen.getByText(/品質タグを除去しました/u)).toBeInTheDocument();
    // escape 警告(自動修正済み)も表示される
    expect(screen.getByText(/未エスケープの括弧/u)).toBeInTheDocument();
    const { slots } = useSlotStore.getState();
    expect(slots.subject).toEqual([{ name: "1girl" }]);
    expect(slots.expression).toEqual([{ name: "smile", weight: 0.8 }]);
    // 全置換: 取り込み前のタグは消える
    expect(slots.attire).toEqual([]);
    // リクエストは選択中モデルで送られる
    const body = JSON.parse(String(fetchMock.mock.calls[0][1]?.body));
    expect(body.model).toBe("noobai-xl-vpred");
  });

  it("取り込み成功でレシピメタが新規扱いにリセットされる", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(DECOMPOSE_RESULT) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().markSaved(1, "旧レシピ", "");
    renderModal();

    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "masterpiece, 1girl, (smile:0.8)" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));

    await screen.findByText("スロットへ反映しました");
    expect(useSlotStore.getState().recipeId).toBeNull();
  });

  it("取り込み成功でlorasがクリアされる", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({ ok: true, json: () => Promise.resolve(DECOMPOSE_RESULT) }),
    );
    vi.stubGlobal("fetch", fetchMock);
    useSlotStore.getState().setLoras([{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }]);
    renderModal();

    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "masterpiece, 1girl, (smile:0.8)" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));

    await screen.findByText("スロットへ反映しました");
    expect(useSlotStore.getState().loras).toEqual([]);
  });

  it("空テキストでは取り込むボタンが無効", () => {
    renderModal();
    expect(screen.getByRole("button", { name: "取り込む" })).toBeDisabled();
  });

  it("失敗時はエラーメッセージを表示する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.resolve({ ok: false, status: 503, json: () => Promise.resolve({}) })),
    );
    renderModal();
    fireEvent.change(screen.getByPlaceholderText(/既存のプロンプトを貼り付け/u), {
      target: { value: "1girl" },
    });
    fireEvent.click(screen.getByRole("button", { name: "取り込む" }));
    expect(await screen.findByText("取り込みに失敗しました")).toBeInTheDocument();
  });
});
