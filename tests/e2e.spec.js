import { test, expect } from "@playwright/test";

/**
 * Injects a lightweight Tauri v2 IPC mock before the app boots so we can test
 * all CheckHash UI flows end-to-end in headless Chromium.
 */
async function mockTauriRuntime(page, { dialogResponses = [], scanSummary = null } = {}) {
  await page.addInitScript(
    ({ dialogResponses, scanSummary }) => {
      let dialogIndex = 0;
      const callbacks = new Map();
      let cbId = 1;

      window.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main" },
        },
        transformCallback(fn) {
          const id = cbId++;
          callbacks.set(id, fn);
          return id;
        },
        unregisterCallback(id) {
          callbacks.delete(id);
        },
        async invoke(cmd, args = {}) {
          if (cmd === "plugin:event|listen" || cmd === "plugin:event|unlisten") {
            return 1;
          }
          if (cmd === "plugin:dialog|open") {
            const resp = dialogResponses[dialogIndex] ?? null;
            dialogIndex++;
            return resp;
          }
          if (cmd === "plugin:opener|open_path") {
            window.__LAST_OPENED_PATH__ = args.path;
            return null;
          }
          if (cmd === "start_scan") {
            window.__LAST_SCAN_REQUEST__ = args.request;
            return scanSummary;
          }
          if (cmd === "cancel_scan") {
            return null;
          }
          return null;
        },
      };

      // Mock clipboard for 1-click COPY button test
      Object.defineProperty(navigator, "clipboard", {
        value: {
          writeText: async (text) => {
            window.__LAST_COPIED_TEXT__ = text;
          },
        },
        configurable: true,
      });
    },
    { dialogResponses, scanSummary }
  );
}

test("renders broadcast HUD in standby state with logo and disabled CTA", async ({ page }) => {
  await mockTauriRuntime(page);
  await page.goto("/");

  await expect(page.locator(".brand-title")).toHaveText("CheckHash");
  await expect(page.locator(".brand-logo")).toBeVisible();
  await expect(page.locator(".live-pill")).toContainText("STANDBY");
  await expect(page.locator(".drop-title")).toContainText("Drop Target Files or Folders");
  await expect(page.locator("button.skew-cta")).toBeDisabled();
});

test("queues files, runs Standard SHA256 creation, shows HASHED pill and COPY button", async ({ page }) => {
  const mockSummary = {
    algorithm: "sha256",
    mode: "Standard Creation Mode",
    baseDir: "C:\\data",
    outputDir: "C:\\custom_out",
    hashFilePath: "C:\\custom_out\\data.sha256",
    corruptedReportPath: null,
    missingReportPath: null,
    processLogPath: "C:\\custom_out\\process.log",
    totalFiles: 1,
    matches: 0,
    mismatches: 0,
    newFiles: 0,
    missingFiles: 0,
    renamedFiles: 0,
    errors: 0,
    cancelled: false,
    durationSecs: 0.12,
    results: [
      {
        relativePath: "hello.txt",
        status: "HASHED",
        calculatedHash: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        expectedHash: null,
        sizeBytes: 2048,
        message: null,
      },
    ],
  };

  await mockTauriRuntime(page, {
    dialogResponses: [["C:\\data"], "C:\\custom_out"],
    scanSummary: mockSummary,
  });

  await page.goto("/");

  // Select folder
  await page.getByRole("button", { name: "Select Folder" }).click();
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("button.skew-cta")).toBeEnabled();

  // Choose custom save directory
  await page.getByRole("button", { name: "Choose" }).click();
  await expect(page.locator(".save-path")).toHaveText("C:\\custom_out");

  // Run CheckHash
  await page.locator("button.skew-cta").click();

  // Status pill should show HASHED (not VERIFIED since matches === 0)
  await expect(page.locator(".live-pill")).toContainText("HASHED");
  await expect(page.locator(".note-cell")).toContainText("2.00 KB");

  // 1-click COPY button
  const copyBtn = page.getByRole("button", { name: "COPY" });
  await copyBtn.click();
  await expect(page.getByRole("button", { name: "COPIED" })).toBeVisible();
  const copied = await page.evaluate(() => window.__LAST_COPIED_TEXT__);
  expect(copied).toBe("2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
});

test("filters validation results (MATCH, CORRUPT, NEW, MISSING) and supports + ADD", async ({ page }) => {
  const mockSummary = {
    algorithm: "sha256",
    mode: "Standard Validation Mode",
    baseDir: "C:\\data",
    outputDir: "C:\\data",
    hashFilePath: "C:\\data\\data.sha256",
    corruptedReportPath: "C:\\data\\corrupted_report.md",
    missingReportPath: "C:\\data\\missing_report.md",
    processLogPath: "C:\\data\\process.log",
    totalFiles: 3,
    matches: 1,
    mismatches: 1,
    newFiles: 1,
    missingFiles: 1,
    renamedFiles: 0,
    errors: 0,
    cancelled: false,
    durationSecs: 0.25,
    results: [
      { relativePath: "ok.txt", status: "MATCH", calculatedHash: "aaa", expectedHash: "aaa", sizeBytes: 100, message: null },
      { relativePath: "bad.txt", status: "CORRUPT", calculatedHash: "bbb", expectedHash: "ccc", sizeBytes: 200, message: "Hash mismatch" },
      { relativePath: "new.txt", status: "NEW", calculatedHash: "ddd", expectedHash: null, sizeBytes: 300, message: "New file" },
      { relativePath: "gone.txt", status: "MISSING", calculatedHash: null, expectedHash: "eee", sizeBytes: 0, message: "Missing on disk" },
    ],
  };

  await mockTauriRuntime(page, {
    dialogResponses: [["C:\\data"], ["C:\\data\\extra.txt"]],
    scanSummary: mockSummary,
  });

  await page.goto("/");
  await page.getByRole("button", { name: "Select Folder" }).click();
  await page.locator("button.skew-cta").click();

  await expect(page.locator(".live-pill")).toContainText("1 CORRUPT");
  await expect(page.locator("tbody tr")).toHaveCount(4);

  // Filter by CORRUPT
  await page.getByRole("button", { name: /Corrupt/i }).click();
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody")).toContainText("bad.txt");

  // Queue another file with + Add without clearing results
  await page.getByRole("button", { name: "+ Add" }).click();
  await expect(page.locator(".lower-meta .meta-segment").first()).toContainText("2");
});

test("switches to CRC32 filename mode in footer", async ({ page }) => {
  await mockTauriRuntime(page);
  await page.goto("/");

  await page.locator(".algo-select").selectOption("crc32");
  await expect(page.locator(".lower-third")).toContainText("CRC32 FILENAME TAG / VALIDATE");
});
