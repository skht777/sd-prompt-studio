import { expect, test } from "@playwright/test";

// M3a DoD: デザイナー経由の適用が表情スロットに反映され、直列化に出る
test("表情デザイナーでプリセットを適用すると表情スロットと直列化に反映される", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByLabel("モデル")).not.toHaveValue("");

  await page.getByRole("button", { name: "🎭 表情デザイナー" }).click();
  const dialog = page.getByRole("dialog", { name: "表情デザイナー" });
  await expect(dialog).toBeVisible();

  // 感情で絞り込み → プリセット選択 → 構成中タグに反映
  await dialog.getByRole("button", { name: "喜", exact: true }).click();
  await dialog.getByRole("button", { name: /^喜び/u }).click();
  await expect(dialog.getByTestId("designer-tags")).toContainText("smile");

  await dialog.getByRole("button", { name: "表情スロットに適用" }).click();
  await expect(dialog).not.toBeVisible();
  await expect(page.getByTestId("slot-expression")).toContainText("smile");
  await expect(page.getByTestId("prompt-preview")).toContainText("smile", { timeout: 10_000 });
});
