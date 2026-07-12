import { expect, test } from "@playwright/test";

// M4b DoD: エクスポート 3 形式の内容検証(API 直叩き)+ text の UI 実ダウンロード
// (request.post / waitForEvent("download") とも e2e 初出のパターン — m4-design §6)

// seeds ファイル名昇順の先頭 = UI 既定モデル
const MODEL = "illustrious-xl-v01";
const BOARD = {
  model: MODEL,
  slots: {
    subject: [{ name: "1girl" }],
    attire: [{ name: "school uniform", weight: 0.8 }],
    location: [{ name: "classroom" }],
  },
  loras: [{ name: "TestLoRA", model_weight: 0.7, clip_weight: 0.4 }],
};

test("text形式が直列化とネガと推奨パラメータとLoRA行を返す", async ({ request }) => {
  const res = await request.post("/api/export", { data: { ...BOARD, format: "text" } });
  expect(res.ok()).toBeTruthy();
  const { files, notes } = (await res.json()) as {
    files: Record<string, string>;
    notes: string[];
  };
  const content = files["prompt.txt"];
  expect(content).toContain("(school uniform:0.8)");
  // プリセット品質タグ
  expect(content).toContain("masterpiece");
  expect(content).toContain("Negative prompt:");
  expect(content).toContain("# CFG ");
  expect(content).toContain("<lora:TestLoRA:0.7:0.4>");
  expect(notes).toHaveLength(0);
});

test("wildcard形式がテンプレと軸別ファイルを返しネガを含まない", async ({ request }) => {
  const res = await request.post("/api/export", { data: { ...BOARD, format: "wildcard" } });
  expect(res.ok()).toBeTruthy();
  const { files, notes } = (await res.json()) as {
    files: Record<string, string>;
    notes: string[];
  };
  const template = files["prompt-template.txt"];
  expect(template).toContain("__sdps/subject__");
  expect(template).toContain("__sdps/attire__");
  // 品質タグ埋め込み(tail)
  expect(template).toContain("masterpiece");
  expect(files["sdps/attire.txt"]).toContain("(school uniform:0.8)");
  expect(template).not.toContain("Negative");
  // 配置手順の notes
  expect(notes.some((n) => n.includes("wildcards"))).toBeTruthy();
});

test("json形式がスキーマキーとボードを返しname省略時はキーを出さない", async ({ request }) => {
  const res = await request.post("/api/export", { data: { ...BOARD, format: "json" } });
  expect(res.ok()).toBeTruthy();
  const { files } = (await res.json()) as { files: Record<string, string> };
  const recipe = JSON.parse(files["recipe.json"]) as Record<string, unknown>;
  expect(recipe.schema).toBe("sd-prompt-studio/recipe@1");
  expect(recipe.model).toBe(MODEL);
  expect(recipe).not.toHaveProperty("name");
  expect(recipe).not.toHaveProperty("exported_at");
  expect(recipe.loras).toHaveLength(1);
});

test("UIからtext形式をダウンロードできる", async ({ page }) => {
  await page.goto("/");
  // 空ボードでは導線が出ない(早期 return)ため先にタグを投入する
  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });

  await page.getByRole("button", { name: "エクスポート ▾" }).click();
  await page.getByRole("button", { name: "テキスト (.txt)" }).click();
  const modal = page.getByRole("dialog", { name: "エクスポート結果" });
  await expect(modal).toContainText("prompt.txt");

  const downloadPromise = page.waitForEvent("download");
  await modal.getByRole("button", { name: "prompt.txt を保存" }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe("prompt.txt");
});
