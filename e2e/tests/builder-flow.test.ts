import { expect, test } from "@playwright/test";

// M1c DoD: 「タグ選択 → 直列化 → コピー」の主要フロー(roadmap-design)
test("検索→投入→直列化→コピーの主要フローが通る", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");

  // 検索して投入(school uniform は axis=attire → 服装スロットへ自動振り分け)
  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page
    .getByRole("button", { name: /school uniform/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");

  // 直列化とトークンカウントがプレビューに反映される(school uniform = 2 トークン)
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });
  await expect(page.getByTestId("token-total")).toContainText("2 / 75");

  // コピーでクリップボードに直列化文字列が入る
  await page.getByRole("button", { name: "コピー", exact: true }).click();
  const clipboard = await page.evaluate(() => navigator.clipboard.readText());
  expect(clipboard).toBe("school uniform");
});
