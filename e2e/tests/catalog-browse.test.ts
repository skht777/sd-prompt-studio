import { expect, test } from "@playwright/test";

test("検索なしで軸→グループ→タグとブラウズして投入できる", async ({ page }) => {
  await page.goto("/");

  // クエリ空のまま軸チップ → グループ展開 → タグ投入
  // 軸チップは "服装"(exact)、グループ行の accessible name は "▸ 服装" (折りたたみ記号込み)で区別する
  await page.getByRole("button", { name: "服装", exact: true }).click();
  // トップグループの行を開く
  await page.getByRole("button", { name: "▸ 服装" }).click();
  await page.getByRole("button", { name: /制服/u }).click();
  await page.getByText("school uniform", { exact: true }).click();

  await expect(page.getByTestId("slot-attire")).toContainText("school uniform", {
    timeout: 10_000,
  });
});

test("検索結果からⓘでグループへ横歩きできる", async ({ page }) => {
  await page.goto("/");

  await page.getByPlaceholder("タグを検索(日本語可)").fill("せいふく");
  await page.getByText("school uniform").first().hover();
  await page.getByRole("button", { name: "school uniform の詳細" }).click();
  // 非 exact だと検索結果行の accessible name(ja訳「学校制服」を含む)にも部分一致してしまうため exact 指定
  await page.getByRole("button", { name: "制服", exact: true }).click();

  // 検索が解除されブラウズモードでグループが展開されている
  await expect(page.getByPlaceholder("タグを検索(日本語可)")).toHaveValue("");
  await expect(page.getByText("serafuku", { exact: true })).toBeVisible({ timeout: 10_000 });
});
