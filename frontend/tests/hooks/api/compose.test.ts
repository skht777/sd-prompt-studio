import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { composeOptions, toComposePayload } from "../../../src/hooks/api/compose";
import { emptySlots } from "../../../src/stores/slotStore";

describe("toComposePayload", () => {
  it("空スロットを落としweightは定義時のみ含める", () => {
    const slots = emptySlots();
    slots.expression = [{ name: "smile", weight: 0.8 }];
    slots.attire = [{ name: "school uniform" }];
    expect(toComposePayload(slots)).toEqual({
      expression: [{ name: "smile", weight: 0.8 }],
      attire: [{ name: "school uniform" }],
    });
  });

  it("全スロットが空なら空オブジェクトを返す", () => {
    expect(toComposePayload(emptySlots())).toEqual({});
  });
});

describe("composeOptions", () => {
  it("モデル未選択かつloras空またはpayload空loras空のときはクエリを無効化する", () => {
    expect(composeOptions(null, { expression: [{ name: "smile" }] }, "a1111", []).enabled).toBe(
      false,
    );
    expect(composeOptions("noobai-xl-vpred", {}, "a1111", []).enabled).toBe(false);
    expect(
      composeOptions("noobai-xl-vpred", { expression: [{ name: "smile" }] }, "a1111", []).enabled,
    ).toBe(true);
  });

  it("LoRAのみ(スロット空)でもクエリを有効化する", () => {
    expect(
      composeOptions("noobai-xl-vpred", {}, "a1111", [
        { name: "my_lora", model_weight: 0.8, clip_weight: 0.7 },
      ]).enabled,
    ).toBe(true);
  });

  it("リクエストボディにprofileとlorasを載せる", async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve({
        ok: true,
        json: () =>
          Promise.resolve({
            prompt: "",
            negative: "",
            tokens: { total: 0, per_tag: [], chunks: [] },
            negative_tokens: { total: 0, chunks: [] },
            warnings: [],
            lora_suffix: "",
          }),
      }),
    );
    vi.stubGlobal("fetch", fetchMock);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });

    const payload = { expression: [{ name: "smile" }] };
    const loras = [{ name: "my_lora", model_weight: 0.8, clip_weight: 0.7 }];
    await client.fetchQuery(composeOptions("noobai-xl-vpred", payload, "truncate", loras));

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/compose",
      expect.objectContaining({
        body: JSON.stringify({
          model: "noobai-xl-vpred",
          profile: "truncate",
          slots: payload,
          loras,
        }),
      }),
    );
    vi.unstubAllGlobals();
  });
});
