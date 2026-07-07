// Playwright E2E テスト設定
// - E2E 専用ポート (8801/5874) で開発サーバー (8000/5173) と共存可能
// - webServer が backend (cargo run) + frontend (vite) を自動起動

import path from "node:path";
import { defineConfig } from "@playwright/test";

const projectRoot = path.resolve(import.meta.dirname, "..");

const BACKEND_PORT = 8801;
const FRONTEND_PORT = 5874;

export default defineConfig({
  testDir: "./tests",
  timeout: 30_000,
  retries: 1,
  reporter: [["html", { open: "never" }], ["list"]],

  webServer: [
    {
      // ミニカタログを生成してから起動する(fixtures はビルド成果物なので gitignored)
      // user.sqlite は毎回削除してから専用パスで新規作成する(レシピ系 e2e の再現性確保)
      command: `bash -c "python3 ../pipeline/build_catalog.py --mini --out ../e2e/fixtures/catalog-mini.sqlite && rm -f ../e2e/fixtures/user-e2e.sqlite ../e2e/fixtures/user-e2e.sqlite-wal ../e2e/fixtures/user-e2e.sqlite-shm && exec cargo run -- --port ${BACKEND_PORT} --catalog ../e2e/fixtures/catalog-mini.sqlite --user-db ../e2e/fixtures/user-e2e.sqlite"`,
      cwd: path.join(projectRoot, "backend"),
      port: BACKEND_PORT,
      reuseExistingServer: false,
      timeout: 120_000,
    },
    {
      command: `VITE_API_PORT=${BACKEND_PORT} npx vite --port ${FRONTEND_PORT}`,
      cwd: path.join(projectRoot, "frontend"),
      port: FRONTEND_PORT,
      reuseExistingServer: false,
      timeout: 30_000,
    },
  ],

  use: {
    baseURL: `http://localhost:${FRONTEND_PORT}`,
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },

  projects: [{ name: "chromium", use: { browserName: "chromium" } }],
});
