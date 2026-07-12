import { expect, test } from "@playwright/test";

// M4b DoD: レシピ保存 → 開く(ボード復元 — e2e 未踏区間)→ エクスポートの連結
// user DB は run 単位でしかリセットされないため 1 テスト内完結 + 動的一意名で
// ワーカー並列・retry 残留の両方に耐える(m4-design §6)
test("レシピ保存→開く→エクスポートの主要フローが通る", async ({ page }) => {
  const recipeName = `export-e2e-${Date.now()}`;
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  // タグ投入(mini カタログの実績語彙)
  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");

  // 保存
  await page.getByRole("button", { name: "保存", exact: true }).click();
  await page.getByLabel("レシピ名").fill(recipeName);
  await page.getByRole("button", { name: "保存する" }).click();
  await expect(page.getByTestId("recipe-name")).toContainText(recipeName);

  // リロードで空ボードへ戻し、「開く」で復元されることを確認(e2e 未踏だった区間)
  await page.reload();
  await expect(page.getByLabel("モデル")).not.toHaveValue("");
  await page.getByRole("button", { name: "レシピ一覧" }).click();
  await page.getByRole("button", { name: `${recipeName} を開く` }).click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");
  await expect(page.getByTestId("recipe-name")).toContainText(recipeName);

  // エクスポート(json): 開いたレシピの名前が自動採用され recipe.json に載る
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });
  await page.getByRole("button", { name: "エクスポート ▾" }).click();
  await page.getByRole("button", { name: "レシピ JSON" }).click();
  const modal = page.getByRole("dialog", { name: "エクスポート結果" });
  await expect(modal).toContainText("recipe.json");

  const downloadPromise = page.waitForEvent("download");
  await modal.getByRole("button", { name: "recipe.json を保存" }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe("recipe.json");
});
