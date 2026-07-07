import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PreviewPane } from "../../src/components/PreviewPane";
import { emptySlots, useSlotStore } from "../../src/stores/slotStore";

const COMPOSE_RESULT = {
  prompt: "smile, school uniform",
  tokens: {
    total: 4,
    per_tag: [
      { tag: "smile", count: 1 },
      { tag: "school uniform", count: 2 },
    ],
    chunks: [4],
  },
};

function renderPane() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <PreviewPane />
    </QueryClientProvider>,
  );
}

describe("PreviewPane", () => {
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots() });
  });

  it("compose結果のトークン数と直列化文字列を表示する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(COMPOSE_RESULT) }),
    );
    useSlotStore.getState().addTag("expression", "smile");
    useSlotStore.getState().addTag("attire", "school uniform");
    renderPane();

    expect(await screen.findByText("smile, school uniform")).toBeInTheDocument();
    expect(screen.getByTestId("token-total")).toHaveTextContent("4 / 75");
  });

  it("スロットが空のときはAPIを呼ばずプレースホルダを出す", () => {
    const fetchMock = vi.fn();
    vi.stubGlobal("fetch", fetchMock);
    renderPane();

    expect(fetchMock).not.toHaveBeenCalled();
    expect(screen.getByTestId("prompt-preview")).toHaveTextContent(
      "タグを追加するとここに直列化結果が表示されます",
    );
    expect(screen.getByRole("button", { name: "コピー" })).toBeDisabled();
  });

  it("コピーでクリップボードに直列化文字列を書き込む", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({ ok: true, json: () => Promise.resolve(COMPOSE_RESULT) }),
    );
    const writeText = vi.fn().mockResolvedValue(undefined);
    // jsdom に navigator.clipboard が無いためテスト内でのみ定義する
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    useSlotStore.getState().addTag("expression", "smile");
    renderPane();
    await screen.findByText("smile, school uniform");

    fireEvent.click(screen.getByRole("button", { name: "コピー" }));

    expect(writeText).toHaveBeenCalledWith("smile, school uniform");
    expect(await screen.findByText("コピーしました")).toBeInTheDocument();
  });
});
