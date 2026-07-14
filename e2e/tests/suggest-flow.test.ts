import { expect, test } from "@playwright/test";

// m4-design §4: タグ投入 → サジェスト行に候補 → 採用 → スロットと直列化に反映。
// 否定検証(空ボード時に行が出ない — スタートパネル前面時)も同ファイルで行う。
// 投入順は「検索 → シードチップ」: 空ボードで先に検索することで、検索結果ボタンの
// locator がサジェストチップと衝突しない(サジェスト行はまだ無い)。検索投入で
// スタートパネルが縮退バーへ畳まれるため、シードチップの前面クリック問題も避けられる
test("タグ投入でサジェスト行が湧き採用でスロットと直列化に反映される", async ({ page }) => {
  await page.goto("/");

  // 否定検証: 空ボード(スタートパネル前面)では共起(PMI)チップが 1 つも無い。
  // 定番チップ(M5 空スロット縮退・spec §3「共起サジェスト > 定番」)は
  // ボードが空である限り意図的に残るため、行の有無ではなく PMI ラベルの有無で判定する
  await expect(page.getByTestId("starter-panel")).toBeVisible();
  await expect(page.locator('[data-testid^="suggest-row-"]').getByText(/^PMI /u)).toHaveCount(0);

  // 検索から classroom を投入。aside(complementary)は TagCatalog と PreviewPane の
  // 2 つあるが、この時点ではボードが空で PreviewPane はボタンを描画しないため、
  // .first() は DOM 順で先の TagCatalog 側に一意に解決される
  // (種カードは aside を使わないため干渉しない)
  await page.getByPlaceholder("タグを検索(日本語可)").fill("classroom");
  await page
    .getByRole("complementary")
    .getByRole("button", { name: /classroom/u })
    .first()
    .click();
  await expect(page.getByTestId("slot-location")).toContainText("classroom");
  // 投入によりスタートパネルは縮退バーへ(前面問題なくシードチップを押せる)
  await expect(page.getByTestId("starter-panel")).not.toBeVisible();

  // subject シードチップから 1girl(exact: サジェストチップの
  // 「1girl をサジェストから追加」と部分一致で衝突しないように)
  await page.getByRole("button", { name: "1girl を追加", exact: true }).click();

  // attire 軸のサジェスト行に school uniform(1girl と classroom の両方と共起 = matched 2)
  const row = page.getByTestId("suggest-row-attire");
  await expect(row).toBeVisible({ timeout: 10_000 });
  await row.getByRole("button", { name: "school uniform をサジェストから追加" }).click();

  // スロットと直列化に反映される
  await expect(page.getByTestId("slot-attire")).toContainText("school uniform");
  await expect(page.getByTestId("prompt-preview")).toContainText("school uniform", {
    timeout: 10_000,
  });

  // 採用済みタグは行から消える(既存タグ除外)
  await expect(
    row.getByRole("button", { name: "school uniform をサジェストから追加" }),
  ).toHaveCount(0);
});
