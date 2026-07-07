import { expect, test } from "@playwright/test";

// M1c DoD: 「タグ選択 → 直列化 → コピー」の主要フロー(M2a でプリセット品質タグが自動付与される)
test("検索→投入→直列化→コピーの主要フローが通る", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");

  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");

  // 直列化: ユーザータグ + プリセット品質タグ(既定 = 一覧先頭のプリセット)
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("prompt-preview")).toContainText("masterpiece");
  await expect(page.getByTestId("token-total")).toContainText("/ 75");

  await page.getByRole("button", { name: "コピー", exact: true }).first().click();
  const clipboard = await page.evaluate(() => navigator.clipboard.readText());
  expect(clipboard).toContain("school uniform");
  expect(clipboard).toContain("masterpiece");
});
