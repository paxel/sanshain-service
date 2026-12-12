import { test, expect, openGraphPanelOf, closeGraphPanel } from "./fixtures.js";
import fs from "fs";
import path from "path";

// Takes the screenshot and asserts the file was written and is not empty, so
// a capture that breaks fails the recording instead of leaving a gap in the docs.
/**
 * @param {import("@playwright/test").Page | import("@playwright/test").Locator} target
 * @param {import("@playwright/test").PageScreenshotOptions & { path: string }} options
 */
const capture = async (target, options) => {
  await target.screenshot(options);
  expect(fs.statSync(options.path).size, options.path).toBeGreaterThan(0);
};

// The live-update stream stays open by design, so "networkidle" would never
// arrive: these tests get an empty stream, which the page retries quietly.
test.beforeEach(async ({ page }) => {
  await page.route("**/api/sse/updates", (route) =>
    route.fulfill({ status: 200, contentType: "text/event-stream", body: "" }),
  );
});

/** @typedef {{ applySockeGimmick?: (theme: string) => void }} GimmickWindow A page may put this theme hook on `window`. */

test.describe("Sanshain Screenshot Capture", () => {
  const screenshotDir = "site/assets/images";
  const token = process.env.SANSHAIN_TOKEN;

  test.beforeEach(async ({ page, context }, testInfo) => {
    // Set viewport size for high-quality screenshots
    await page.setViewportSize({ width: 1440, height: 900 });

    // Enable console logging
    page.on("console", (msg) => {
      console.log(`[BROWSER ${testInfo.title}]: ${msg.text()}`);
    });

    // Public pages don't need auth
    const isPublic =
      testInfo.title.includes("landing") ||
      testInfo.title.includes("login") ||
      testInfo.title.includes("register");

    if (!isPublic) {
      // Inject token and flags via Init Script (runs before any other script)
      await page.addInitScript((t) => {
        if (t) {
          localStorage.setItem("sanshain_token", t);
          document.cookie = `sanshain_token=${t};path=/;max-age=3600`;
        }
        localStorage.setItem("sanshain_theme", "light");
        window.SANSHAIN_FAST_SCREENSHOT = true;
      }, token);

      // Also inject cookie via context for API calls from common.js
      if (token) {
        await context.addCookies([
          {
            name: "sanshain_token",
            value: token,
            domain: "localhost",
            path: "/",
          },
        ]);
      }
    }
  });

  /** @param {import("@playwright/test").Page} page */
  const ensureLoaderHidden = async (page) => {
    // Fast check for loader hidden state
    try {
      await page.waitForSelector("#app-loader", { state: "hidden", timeout: 5000 });
    } catch {
      // Force hide if it's stuck
      await page.evaluate(() => {
        const loader = document.getElementById("app-loader");
        if (loader) {
          loader.classList.add("hidden");
          loader.style.display = "none";
        }
      });
    }
  };

  /**
   * @param {import("@playwright/test").Page} page
   * @param {string} theme
   */
  const setTheme = async (page, theme) => {
    await page.evaluate((t) => {
      document.cookie = `sanshain_theme=${t};path=/;max-age=31536000;SameSite=Lax`;
      if (t === "dark") {
        document.documentElement.classList.add("dark");
      } else {
        document.documentElement.classList.remove("dark");
      }
      // Re-trigger gimmicks if any
      const themed = /** @type {GimmickWindow} */ (window);
      if (themed.applySockeGimmick) themed.applySockeGimmick(t);
    }, theme);
    await page.waitForTimeout(500); // Wait for theme transition
  };

  test("Capture landing page", async ({ page }) => {
    await page.goto("/", { waitUntil: "domcontentloaded" });
    await page.waitForSelector('img[alt="Sanshain Logo"]');
    await page.waitForSelector("#activity-chart rect");
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "landing.png") });

    // Dark mode landing
    await setTheme(page, "dark");
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "landing_dark.png") });
  });

  test("Capture login page", async ({ page, context }) => {
    // Clear cookies and localStorage for this test to show login
    await context.clearCookies();
    await page.goto("/account.html", { waitUntil: "domcontentloaded" });
    await page.evaluate(() => {
      localStorage.clear();
    });
    await page.reload({ waitUntil: "domcontentloaded" });

    await ensureLoaderHidden(page);
    await page.waitForSelector("#auth-screen:not(.hidden)");
    await capture(page, { path: path.join(screenshotDir, "login.png") });

    // Switch to register
    await page.click("#tab-register");
    await page.waitForTimeout(500);
    await capture(page, { path: path.join(screenshotDir, "register.png") });
  });

  test("Capture user dashboard", async ({ page }) => {
    await page.goto("/account.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector("#account-dashboard:not(.hidden)");
    await capture(page, { path: path.join(screenshotDir, "user_dashboard.png") });
  });

  test("Capture services and drill-down", async ({ page }) => {
    await page.goto("/producers.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector(".endpoint-card", { timeout: 30000 });
    await capture(page, { path: path.join(screenshotDir, "producers_list.png") });

    // Click on config-service (from demo2)
    const svcCard = page.locator(".endpoint-card", { hasText: "config-service" }).first();
    await svcCard.click();
    await page.waitForFunction(() => document.body.innerText.includes("config-service"), {
      timeout: 20000,
    });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "producer_versions.png") });

    // Click on the newest version entry of the timeline
    const versionCard = page.locator(".endpoint-card", { hasText: /\d+\.\d+\.\d+/ }).first();
    await versionCard.click();
    await page.waitForSelector(".endpoint-card", { timeout: 30000 });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "version_endpoints.png") });
  });

  test("Capture YAML viewer", async ({ page }) => {
    test.setTimeout(300000); // 5 minutes
    // Navigate directly to a YAML view; without a version param the viewer
    // loads the endpoint's blame trail and selects the newest version.
    await page.goto("/yaml.html?service=ml-inference&api_type=openapi&path=/predict&method=POST", {
      waitUntil: "domcontentloaded",
    });
    await ensureLoaderHidden(page);

    // Optional network idle, don't fail if it doesn't happen
    await page.waitForLoadState("networkidle", { timeout: 15000 }).catch(() => {
      // The network going idle is optional: the capture goes on without it.
    });

    // Wait for content that indicates YAML is loaded - use locator for more stability
    await page.locator("text=openapi:").first().waitFor({ timeout: 60000 });

    await page.waitForTimeout(3000);
    await capture(page, { path: path.join(screenshotDir, "yaml_viewer.png") });
  });

  test("Capture dependency graph", async ({ page }) => {
    test.setTimeout(300000); // 5 minutes
    await page.goto("/graph.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector("#custom-graph", { timeout: 30000 });

    // Wait for ANY graph node
    await page.waitForSelector("g.graph-node", { timeout: 120000 });

    // Give it plenty of time for the layout to stabilize and zoom-to-fit
    await page.waitForTimeout(15000);
    await capture(page, { path: path.join(screenshotDir, "graph.png") });

    /*
    // Click on a node to show details - use dispatchEvent for more reliability on SVG
    const node = page.locator('g.graph-node').filter({ hasText: /api-middleware/i }).first();
    if (await node.isVisible()) {
        await node.evaluate(el => el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })));
        await page.waitForSelector('.node-popup', { state: 'visible', timeout: 30000 });
        await page.waitForTimeout(2000);
        await capture(page, { path: path.join(screenshotDir, 'graph_details.png') });
        // Close popup by clicking outside
        await page.mouse.click(10, 10);
        await page.waitForTimeout(1000);
    }
    */

    // Horizontal mode
    await openGraphPanelOf(page, "#graph-direction-toggle");
    await page.click("#graph-direction-toggle");
    await closeGraphPanel(page);
    await page.waitForTimeout(5000);
    await capture(page, { path: path.join(screenshotDir, "graph_horizontal.png") });

    // Dark mode
    await setTheme(page, "dark");
    await page.waitForTimeout(2000);
    await capture(page, { path: path.join(screenshotDir, "graph_dark.png") });
  });

  test("Capture release graphs (main, branch, timeline, diff)", async ({ page }) => {
    test.setTimeout(300000);
    await page.goto("/graph.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector("#custom-graph", { timeout: 30000 });
    await page.waitForSelector("g.graph-node", { timeout: 120000 });

    // The rail of controls beside the graph (san-1068) — the cropped shot
    // keeps the labels legible on mobile-width doc pages.
    await capture(page.locator("#graph-fs-rail"), {
      path: path.join(screenshotDir, "graph_rail_crop.png"),
    });

    // Main view: trunk pin set, red major-lag conflict, dangling pin.
    await openGraphPanelOf(page, "#stream-main");
    await page.click("#stream-main");
    await closeGraphPanel(page);
    await page.waitForTimeout(8000);
    await capture(page, { path: path.join(screenshotDir, "graph_main.png") });
    await capture(page.locator("#graph-legend"), {
      path: path.join(screenshotDir, "graph_legend_main_crop.png"),
    });

    // Timeline slider (visible in the main and branch views).
    const timelineRow = page.locator("#graph-timeline-row");
    if (await timelineRow.isVisible()) {
      await capture(timelineRow, {
        path: path.join(screenshotDir, "graph_timeline_crop.png"),
      });
    }

    // Branch view: the release cut's pin set, hotfix + dangling included.
    await openGraphPanelOf(page, "#graph-branch-select");
    await page.selectOption("#graph-branch-select", "release-maribou");
    await closeGraphPanel(page);
    await page.waitForTimeout(8000);
    await capture(page, { path: path.join(screenshotDir, "graph_branch.png") });

    // Compare: branch vs main, structured diff rendered below the panel.
    await openGraphPanelOf(page, "#diff-left");
    await page.selectOption("#diff-left", "release-maribou");
    await closeGraphPanel(page);
    await openGraphPanelOf(page, "#diff-right");
    await page.selectOption("#diff-right", "main");
    await closeGraphPanel(page);
    await openGraphPanelOf(page, '[data-click="runGraphDiff"]');
    await page.click('button:has-text("Diff")');
    await closeGraphPanel(page);
    await page.waitForFunction(
      () =>
        /** @type {HTMLElement} */ (document.getElementById("graph-diff-output")).innerText.trim()
          .length > 0,
      { timeout: 20000 },
    );
    await page.waitForTimeout(500);
    // One crop spanning the Compare controls and the diff output under them.
    const compareBox = await page.locator("#graph-compare-row").boundingBox();
    const outputBox = await page.locator("#graph-diff-output").boundingBox();
    if (compareBox && outputBox) {
      await capture(page, {
        path: path.join(screenshotDir, "graph_diff_crop.png"),
        clip: {
          x: compareBox.x,
          y: compareBox.y,
          width: Math.max(compareBox.width, outputBox.width),
          height: outputBox.y + outputBox.height - compareBox.y,
        },
      });
    }
  });

  test("Capture producer branch chips", async ({ page }) => {
    await page.goto("/producers.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector(".endpoint-card", { timeout: 30000 });
    const svcCard = page.locator(".endpoint-card", { hasText: "notification-hub" }).first();
    await svcCard.click();
    await page.waitForFunction(() => document.body.innerText.includes("notification-hub"), {
      timeout: 20000,
    });
    await page.waitForTimeout(1500);
    await capture(page, { path: path.join(screenshotDir, "producer_branches.png") });
    // Crop the newest version card: stability, trunk badge, branch chips.
    const versionCard = page.locator(".endpoint-card", { hasText: /\d+\.\d+\.\d+/ }).first();
    if (await versionCard.isVisible()) {
      await capture(versionCard, {
        path: path.join(screenshotDir, "producer_version_card_crop.png"),
      });
    }
  });

  test("Capture audit timeline", async ({ page }) => {
    await page.goto("/audit.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);

    // Wait for entries or error or empty message
    await page
      .waitForFunction(
        () => {
          return (
            !!document.querySelector(".timeline-item") ||
            document.body.innerText.includes("No specification updates found") ||
            document.body.innerText.includes("Error loading timeline")
          );
        },
        { timeout: 15000 },
      )
      .catch(() => {
        console.log("Audit timeline timeout, proceeding anyway");
      });

    await page.waitForTimeout(2000);
    await capture(page, { path: path.join(screenshotDir, "audit.png") });

    // Filter bar crop — date range, action type, wildcards and the Stream
    // filter (trunk / branch tag) in one mobile-friendly strip.
    await capture(page.locator("#audit-filters"), {
      path: path.join(screenshotDir, "audit_filters_crop.png"),
    });

    // Open a diff
    const diffBtn = page.locator('button:has-text("View Changes")').first();
    if (await diffBtn.isVisible()) {
      await diffBtn.click();
      await page.waitForSelector(".d2h-wrapper", { state: "visible", timeout: 10000 }).catch(() => {
        // The capture is taken with or without the diff.
      });
      await page.waitForTimeout(1000);
      await capture(page, { path: path.join(screenshotDir, "audit_diff.png") });
    }

    // Dark mode audit
    await setTheme(page, "dark");
    await page.waitForTimeout(2000);
    await capture(page, { path: path.join(screenshotDir, "audit_dark.png") });
  });

  // The Reports page is the statistics page since 2.17.0 (san-1021).
  test("Capture statistics and observability", async ({ page }) => {
    await page.goto("/reports.html?tab=landscape", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page
      .locator("#statistics-panel-landscape-counts svg")
      .first()
      .waitFor({ timeout: 15000 })
      .catch(() => {
        // The capture is taken with or without the chart.
      });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "statistics.png") });

    await page.goto("/observability.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector('h3:has-text("Health Check")', { timeout: 15000 }).catch(() => {
      // The capture is taken with or without the heading.
    });
    await page.waitForTimeout(2000);
    await capture(page, { path: path.join(screenshotDir, "observability.png") });
  });

  test("Capture clients list", async ({ page }) => {
    await page.goto("/consumers.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector(".endpoint-card", { timeout: 20000 });
    await capture(page, { path: path.join(screenshotDir, "consumers_list.png") });

    // Click on a client to show its requirements
    const clientCard = page.locator(".endpoint-card", { hasText: "InventoryService" }).first();
    if (await clientCard.isVisible()) {
      await clientCard.click();
      await page.waitForSelector('span:has-text("InventoryService")');
      await page.waitForTimeout(1000);
      await capture(page, { path: path.join(screenshotDir, "client_details.png") });
    }
  });

  test("Capture admin dashboard sections", async ({ page }) => {
    await page.goto("/admin.html", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.waitForSelector("#admin-dashboard:not(.hidden)", { timeout: 30000 });

    // General overview
    await page.goto("/admin.html#general", { waitUntil: "domcontentloaded" });
    await page.waitForSelector("#admin-dashboard:not(.hidden)", { timeout: 30000 });
    await capture(page, { path: path.join(screenshotDir, "admin_overview.png") });

    // The Users tab
    await page.goto("/admin.html#users", { waitUntil: "domcontentloaded" });
    await page.waitForSelector("#admin-dashboard:not(.hidden)", { timeout: 30000 });
    const usersHeader = page.locator("h2", { hasText: /^Users$/ });
    await usersHeader.scrollIntoViewIfNeeded({ timeout: 10000 });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "admin_users.png") });

    // Snapshot Cleanup, on General
    await page.goto("/admin.html#general", { waitUntil: "domcontentloaded" });
    await page.waitForSelector("#admin-dashboard:not(.hidden)", { timeout: 30000 });
    const cleanupHeader = page.locator("h2", { hasText: /^Snapshot Cleanup$/ });
    await cleanupHeader.scrollIntoViewIfNeeded({ timeout: 10000 });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "admin_snapshot_cleanup.png") });

    // Authentication, on Sign-in
    await page.goto("/admin.html#sign-in", { waitUntil: "domcontentloaded" });
    await page.waitForSelector("#admin-dashboard:not(.hidden)", { timeout: 30000 });
    const authHeader = page.locator("h2", { hasText: /^Authentication$/ });
    await authHeader.scrollIntoViewIfNeeded({ timeout: 10000 });
    // Switch to LDAP to show fields
    await page.click('input[value="ldap"]');
    await page.waitForSelector("#ldap-config-form:not(.hidden)", { timeout: 10000 });
    await page.waitForTimeout(1000);
    await capture(page, { path: path.join(screenshotDir, "admin_auth_ldap.png") });
  });

  // 2.18.0 (san-1034): the pictures of the story steps 13 to 16. The test
  // seeds its own systems, so it runs on any instance with an admin token.
  test("Capture branches, strips, free moves and a Product release", async ({ page, request }) => {
    const headers = { Authorization: `Bearer ${token ?? ""}` };
    /** @param {string} version @param {boolean} [orders] @param {string} [text] */
    const spec = (version, orders = true, text = "OK") =>
      [
        "openapi: 3.0.3",
        "info:",
        "  title: Orders",
        `  version: ${version}`,
        "paths:",
        "  /orders:",
        "    get:",
        "      responses:",
        "        '200':",
        `          description: ${text}`,
        ...(orders
          ? [
              "  /orders/{id}:",
              "    get:",
              "      responses:",
              "        '200':",
              `          description: ${text}`,
            ]
          : []),
      ].join("\n") + "\n";
    await request.post("/admin/settings/branch-rules", {
      headers,
      data: {
        patterns: ["^(?<kind>feature|bugfix|hotfix)/(?<target>release/[^/]+|main|master)/"],
      },
    });
    for (const [version, stability, branch, text] of [
      ["1.5.0", "ga", "master", "OK"],
      ["1.11.0", "ga", "master", "The orders"],
      ["1.12.0", "snapshot", "feature/master/login", "The orders"],
    ]) {
      await request.post("/provide", {
        headers,
        data: {
          producername: "story-orders",
          stability,
          trunk: stability === "ga",
          openapi_yaml: spec(/** @type {string} */ (version), true, /** @type {string} */ (text)),
          git_branch: branch,
          change_url: "https://git.example.test/orders/pull/41",
        },
      });
    }
    for (const [consumer, hash] of [
      ["story-shop", "a1"],
      ["story-app", "b2"],
    ]) {
      await request.get("/require", {
        headers,
        params: {
          consumername: /** @type {string} */ (consumer),
          producername: "story-orders",
          version: "1.5.0",
          path: "/orders",
          method: "GET",
          trunk: "true",
          requires_hash: /** @type {string} */ (hash),
        },
      });
    }
    await request.post("/admin/products", { headers, data: { name: "story-shop-product" } });
    for (const version of ["1.2.0", "1.3.0"]) {
      await request.put("/products/story-shop-product/chart", {
        headers: { ...headers, "Content-Type": "application/yaml" },
        data: `apiVersion: v2\nname: shop\nversion: ${version}\nannotations:\n  sanshain/sales-name: "Bulbao ]|[ - alpha"\ndependencies:\n  - name: story-orders\n    version: 1.11.0\n  - name: story-shop\n    version: ~4.1.0\n`,
      });
    }

    await page.goto("/producers.html?service=story-orders", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    const card = page.locator(".endpoint-card", { hasText: "1.12.0" }).first();
    await card.locator("[data-origin-branch]").waitFor({ timeout: 15000 });
    await capture(card, { path: path.join(screenshotDir, "story_branch_chip.png") });
    const strip = page.locator('[data-version-strip="producer"]');
    await strip.locator("svg").first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(800);
    await capture(strip, { path: path.join(screenshotDir, "story_version_strip.png") });
    const changes = page.locator('[data-endpoint-changes="openapi"]');
    await changes.waitFor({ timeout: 15000 });
    await changes.locator('[data-endpoint-changes-version="1.11.0"] summary').click();
    await capture(changes, { path: path.join(screenshotDir, "story_endpoint_changes.png") });

    await page.goto("/consumers.html?name=story-shop", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    const pin = page.locator("[data-move-proposal]").first();
    await pin.waitFor({ timeout: 15000 });
    await page.locator("[data-pin-moves] summary").first().click();
    const section = page.locator("[data-pin-moves]").first().locator("xpath=..");
    await capture(section, { path: path.join(screenshotDir, "story_free_move.png") });

    await page.goto("/products.html?name=story-shop-product", { waitUntil: "domcontentloaded" });
    await ensureLoaderHidden(page);
    await page.locator('[data-snapshot="1.3.0"] button').click();
    const sheet = page.locator('[data-release-sheet="1.3.0"]');
    await sheet.waitFor({ timeout: 15000 });
    await capture(sheet, { path: path.join(screenshotDir, "story_release_sheet.png") });
  });
});
