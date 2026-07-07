import { expect, test } from "@playwright/test";

// M2a: モデル切替で品質タグ・ネガ・推奨パラメータが即座に再計算される(spec-product §3.1)
test("モデル切替でネガと推奨パラメータが変わりネガをコピーできる", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");

  // タグを1つ投入して compose を発火させる
  await page.getByPlaceholder("タグを検索(日本語可)").fill("smile");
  await page
    .getByRole("button", { name: /^smile/u })
    .first()
    .click();
  await expect(page.getByTestId("prompt-preview")).toContainText("smile", { timeout: 10_000 });

  // 既定(Illustrious v0.1)→ NoobAI V-pred へ切替
  await page.getByLabel("モデル").selectOption("noobai-xl-vpred");
  await expect(page.getByText(/RescaleCFG/u)).toBeVisible();
  await expect(page.getByTestId("negative-preview")).toContainText("bar_censor", {
    timeout: 10_000,
  });

  // ネガのコピー
  await page.getByRole("button", { name: "ネガティブをコピー" }).click();
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  expect(clip).toContain("lowres");
});
