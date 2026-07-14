import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { App } from "../src/App";
import { useSlotStore, emptySlots } from "../src/stores/slotStore";

const PRESETS = [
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
  {
    id: "noobai-xl-vpred",
    arch: "noobai",
    name: "NoobAI XL (V-pred)",
    slot_order: [],
    quality_tags: "masterpiece",
    quality_position: "tail",
    negative_preset: "lowres",
    year_tags: [],
    gen_params: { cfg: "4-5", steps: "28-35", sampler: "Euler", notes: "RescaleCFG" },
    emphasis_policy: "conservative",
    tag_format: "danbooru",
  },
];

function jsonResponse(body: unknown) {
  return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
}

function stubApi() {
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/api/presets/models")) {
        return jsonResponse(PRESETS);
      }
      if (url.includes("/api/seeds/slots")) {
        return jsonResponse({ subject: ["1girl", "solo"], rating: ["general"] });
      }
      // TagCatalog はクエリ未入力時にブラウズモード(GroupBrowser)で /api/groups を叩く
      if (url.includes("/api/groups")) {
        return jsonResponse([]);
      }
      // StarterPanel(SlotBoard 常設)向け: この統合テストでは種の表示自体は検証対象外
      if (url.includes("/api/starters")) {
        return jsonResponse([]);
      }
      // SuggestRow/GroupBrowser(SlotBoard・TagCatalog 常設)向け: 定番縮退・ピン留めの
      // 表示自体はこの統合テストでは検証対象外のため空配列で縮退させる
      if (url.includes("/api/defaults")) {
        return jsonResponse([]);
      }
      return jsonResponse({ status: "ok", version: "0.1.0" });
    }),
  );
}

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
  beforeEach(() => {
    useSlotStore.setState({ slots: emptySlots(), modelId: null, profile: "a1111" });
  });

  it("アプリタイトルが表示される", () => {
    stubApi();
    renderApp();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("sd-prompt-studio");
  });

  it("バックエンド接続成功時にバージョンを表示する", async () => {
    stubApi();
    renderApp();
    expect(await screen.findByText(/ok \(v0\.1\.0\)/u)).toBeInTheDocument();
  });

  it("バックエンド未接続時に未接続と表示する", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("ECONNREFUSED")));
    renderApp();
    expect(await screen.findByText("未接続")).toBeInTheDocument();
  });

  it("タグカタログの検索ボックスが表示される", () => {
    stubApi();
    renderApp();
    expect(screen.getByPlaceholderText("タグを検索(日本語可)")).toBeInTheDocument();
  });

  it("モデルセレクタが一覧を表示し先頭を既定選択する", async () => {
    stubApi();
    renderApp();
    const select = await screen.findByLabelText("モデル");
    // 一覧のロード・既定選択の副作用が非同期のため、値が定まるまで待つ
    await waitFor(() => expect(select).toHaveValue("illustrious-xl-v01"));
    fireEvent.change(select, { target: { value: "noobai-xl-vpred" } });
    expect(useSlotStore.getState().modelId).toBe("noobai-xl-vpred");
  });

  it("出力先セレクタでプロファイルを切り替えられる", async () => {
    stubApi();
    renderApp();
    fireEvent.change(screen.getByLabelText("出力先"), { target: { value: "truncate" } });
    expect(useSlotStore.getState().profile).toBe("truncate");
  });
});
