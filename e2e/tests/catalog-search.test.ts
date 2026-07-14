import { expect, test } from "@playwright/test";

test("日本語かな検索でタグがヒットする", async ({ page }) => {
  await page.goto("/");
  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await expect(page.getByText("school uniform")).toBeVisible({ timeout: 10_000 });
});

test("軸フィルタと短クエリフォールバックで絞り込める", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "表情", exact: true }).click();
  await page.getByPlaceholder("タグを検索(日本語可)").fill("sm");
  await expect(page.getByText("smile", { exact: true })).toBeVisible({ timeout: 10_000 });
  // 服装タグは表情フィルタでは出ない(検索結果ペイン = TagCatalog の aside でスコープする。
  // ページ全体で数えると、M5 の空スロット定番縮退により attire スロットのサジェスト行に
  // 「school uniform」チップが出て衝突する — これは spec 上意図された挙動)
  await expect(page.getByRole("complementary").first().getByText("school uniform")).toHaveCount(0);
});
