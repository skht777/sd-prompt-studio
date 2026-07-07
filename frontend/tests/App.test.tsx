import { render, screen } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { App } from "../src/App";

function renderApp() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>,
  );
}

describe("App", () => {
  it("アプリタイトルが表示される", () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: () => Promise.resolve({ status: "ok", version: "0.1.0" }),
      }),
    );
    renderApp();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("sd-prompt-studio");
  });

  it("バックエンド接続成功時にバージョンを表示する", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: () => Promise.resolve({ status: "ok", version: "0.1.0" }),
      }),
    );
    renderApp();
    expect(await screen.findByText(/ok \(v0\.1\.0\)/u)).toBeInTheDocument();
  });

  it("バックエンド未接続時に未接続と表示する", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));
    renderApp();
    expect(await screen.findByText("未接続")).toBeInTheDocument();
  });

  it("タグカタログの検索ボックスが表示される", () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: () => Promise.resolve({ status: "ok", version: "0.1.0" }),
      }),
    );
    renderApp();
    expect(screen.getByPlaceholderText("タグを検索(日本語可)")).toBeInTheDocument();
  });
});
