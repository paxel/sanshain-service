// A producer's page beyond the happy path: the list search, the full API
// download of a version and what deleting a version asks first. Requests that
// would change the instance are stubbed.
import { test, expect, json } from "./fixtures.js";

const adminPassword = process.env.INITIAL_ADMIN_PASSWORD;
const SERVICE = "producer-page-fixture";

/**
 * Answers the request for exactly this path, never the page itself. Resolves to
 * the function that takes the stub away again.
 * @param {import("@playwright/test").Page} page
 * @param {string} pathname
 * @param {(route: import("@playwright/test").Route) => Promise<void>} handler
 */
const onPath = async (page, pathname, handler) => {
  /** @param {URL} url */
  const matches = (url) => url.pathname === pathname;
  await page.route(matches, handler);
  return () => page.unroute(matches, handler);
};

test.beforeAll(async ({ request }) => {
  if (!adminPassword) throw new Error("INITIAL_ADMIN_PASSWORD is required for the UI tests");
  const login = await request.post("/auth/login", {
    data: { username: "root", password: adminPassword },
  });
  const headers = {
    Authorization: `Bearer ${/** @type {{ token: string }} */ (await json(login)).token}`,
  };
  const res = await request.post("/provide", {
    headers,
    data: {
      producername: SERVICE,
      stability: "snapshot",
      openapi_yaml: [
        "openapi: 3.0.3",
        "info:",
        "  title: Producer page fixture",
        "  version: 1.0.0",
        "paths:",
        "  /stock:",
        "    get:",
        "      responses:",
        "        '200':",
        "          description: OK",
      ].join("\n"),
    },
  });
  if (!res.ok()) throw new Error(`provide: ${String(res.status())}`);
  // What a build says about the system, for the card that can clear it.
  const catalog = await request.put(`/catalog/${SERVICE}`, {
    headers,
    data: {
      catalog_info_yaml: [
        "apiVersion: backstage.io/v1alpha1",
        "kind: Component",
        "metadata:",
        `  name: ${SERVICE}`,
        "  description: Keeps the stock.",
        "spec:",
        "  owner: team-stock",
        "",
      ].join("\n"),
      // san-1051: only a trunk build writes the present-day context.
      trunk: true,
    },
  });
  if (!catalog.ok()) throw new Error(`catalog: ${String(catalog.status())}`);
});

/** @type {string[]} */
let alerts;

test.beforeEach(async ({ page }) => {
  await page.route("**/api/sse/updates", (route) =>
    route.fulfill({ status: 200, contentType: "text/event-stream", body: "" }),
  );
  alerts = [];
  page.on("dialog", (dialog) => {
    alerts.push(dialog.message());
    return dialog.accept();
  });
  await page.goto("/account.html");
  await page.evaluate(() => {
    localStorage.clear();
  });
  await page.reload();
  await page.fill("#login-username", "root");
  await page.fill("#login-password", /** @type {string} */ (adminPassword));
  await page.click('#login-panel button[type="submit"]');
  await expect(page.locator("#dashboard")).toBeVisible({ timeout: 10000 });
});

test("the producer list narrows to what is searched", async ({ page }) => {
  await page.goto("/producers.html");
  const search = page.locator("#service-search");
  await search.fill(SERVICE);
  await expect(page.getByText(SERVICE, { exact: true }).first()).toBeVisible({ timeout: 10000 });
  await search.fill("no-producer-is-called-like-this");
  await expect(page.getByText(SERVICE, { exact: true })).toHaveCount(0);
  await search.fill("");
  await expect(page.getByText(SERVICE, { exact: true }).first()).toBeVisible();
});

test("a version downloads its full API and asks before it is deleted", async ({ page }) => {
  await page.goto(`/producers.html?service=${SERVICE}`);
  const card = page.locator("[data-download]").first();
  await expect(card).toBeVisible({ timeout: 10000 });

  const download = page.waitForEvent("download");
  await card.click();
  expect((await download).suggestedFilename()).toBe(`${SERVICE}-1.0.0.yaml`);

  const fullSpec = `/admin/producers/${SERVICE}/full-spec`;
  const restoreFullSpec = await onPath(page, fullSpec, (route) =>
    route.fulfill({ status: 500, body: "" }),
  );
  await card.click();
  await expect.poll(() => alerts).toContain("Failed to load the full API spec for this version.");
  await restoreFullSpec();

  const dependents = `/admin/producers/${SERVICE}/versions/openapi/1.0.0/dependents`;
  const restoreDependents = await onPath(page, dependents, (route) =>
    route.fulfill({ status: 500, body: "" }),
  );
  await page.locator("[data-delete]").first().click();
  await expect
    .poll(() => alerts.some((a) => a.startsWith("Could not check dependents")))
    .toBe(true);
  await restoreDependents();

  // With nobody pinned, the confirmation says so; the deletion itself is refused here.
  await onPath(page, `/admin/producers/${SERVICE}/versions/openapi/1.0.0`, (route) =>
    route.request().method() === "DELETE"
      ? route.fulfill({ status: 500, contentType: "application/json", body: "{}" })
      : route.continue(),
  );
  await page.locator("[data-delete]").first().click();
  await expect(page.locator("#confirm-message")).toContainText("No Consumers are pinned");
  await page.click("#confirm-yes");
  await expect.poll(() => alerts.some((a) => a.startsWith("Failed to delete:"))).toBe(true);
});

test("what the builds said about a system can be cleared", async ({ page }) => {
  await page.goto(`/producers.html?service=${SERVICE}`);
  await expect(page.locator('[data-context="owner"]')).toContainText("team-stock", {
    timeout: 10000,
  });
  const clear = page.locator("[data-clear-system-info]");
  const information = `/admin/systems/${SERVICE}/information`;
  const restoreInformation = await onPath(page, information, (route) =>
    route.fulfill({ status: 500, contentType: "application/json", body: "{}" }),
  );
  await clear.click();
  await expect
    .poll(() => alerts.some((a) => a.startsWith("Could not clear the system information")))
    .toBe(true);
  await restoreInformation();

  // Cleared, the card with what the builds said goes.
  await clear.click();
  await expect(clear).toHaveCount(0);
});

/** @param {string} version @param {string} stability @param {string | null} ancestor */
const entry = (version, stability, ancestor) => ({
  api_type: "openapi",
  version,
  stability,
  provided_by: "ci",
  updated_at: "2026-12-01T00:00:00Z",
  endpoint_count: 1,
  ancestor,
});

test("patch lines fork like a git graph beside the versions (san-1073)", async ({ page }) => {
  await onPath(page, `/admin/producers/${SERVICE}/versions`, (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify([
        entry("2.6.0", "snapshot", "2.5.0"),
        entry("2.5.1", "ga", "2.5.0"),
        entry("2.5.0", "ga", null),
      ]),
    }),
  );
  await page.goto(`/producers.html?service=${SERVICE}`);
  const lanes = page.locator("svg.version-lanes");
  await expect(lanes.locator("circle")).toHaveCount(3, { timeout: 10000 });
  const x = (/** @type {string} */ v) =>
    lanes.locator(`circle[data-version="${v}"]`).getAttribute("cx");
  // 2.6.0 and the patch 2.5.1 sit on lanes of their own and both lead to 2.5.0.
  expect(await x("2.6.0")).toBe(await x("2.5.0"));
  expect(await x("2.5.1")).not.toBe(await x("2.5.0"));
  await expect(lanes.locator('path[data-from="2.6.0"][data-to="2.5.0"]')).toHaveCount(1);
  await expect(lanes.locator('path[data-from="2.5.1"][data-to="2.5.0"]')).toHaveCount(1);
});

test("without patch lines the versions run on one lane (san-1073)", async ({ page }) => {
  await onPath(page, `/admin/producers/${SERVICE}/versions`, (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify([
        entry("2.6.0", "snapshot", "2.5.1"),
        entry("2.5.1", "ga", "2.5.0"),
        entry("2.5.0", "ga", null),
      ]),
    }),
  );
  await page.goto(`/producers.html?service=${SERVICE}`);
  const lanes = page.locator("svg.version-lanes");
  await expect(lanes.locator("circle")).toHaveCount(3, { timeout: 10000 });
  const xs = await lanes
    .locator("circle")
    .evaluateAll((dots) => dots.map((d) => d.getAttribute("cx")));
  expect(new Set(xs).size).toBe(1);
  await expect(lanes.locator("path")).toHaveCount(2);
});

test("the diff picker starts on the newest version and its ancestor (san-1074)", async ({
  page,
}) => {
  const versions = [
    entry("2.6.0", "snapshot", "2.5.0"),
    entry("2.5.1", "ga", "2.5.0"),
    entry("2.5.0", "ga", null),
  ];
  const restore = await onPath(page, `/admin/producers/${SERVICE}/versions`, (route) =>
    route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(versions) }),
  );
  await page.goto(`/producers.html?service=${SERVICE}`);
  await expect(page.locator('select[data-diff-side="to"]')).toHaveValue("2.6.0", {
    timeout: 10000,
  });
  await expect(page.locator('select[data-diff-side="from"]')).toHaveValue("2.5.0");
  await restore();

  // Without an ancestor the second-newest is the start, as before.
  versions[0] = entry("2.6.0", "snapshot", null);
  await onPath(page, `/admin/producers/${SERVICE}/versions`, (route) =>
    route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(versions) }),
  );
  await page.goto(`/producers.html?service=${SERVICE}`);
  await expect(page.locator('select[data-diff-side="from"]')).toHaveValue("2.5.1", {
    timeout: 10000,
  });
});

/** Answers `GET /admin/systems/retired` with `names`. @param {import("@playwright/test").Page} page @param {string[]} names */
const retiredAre = (page, names) =>
  onPath(page, "/admin/systems/retired", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({
        retired: names.map((name) => ({
          name,
          retired_at: "2026-12-14T00:00:00Z",
          retired_by: "root",
        })),
      }),
    }),
  );

test("a retired producer is hidden until Show retired, then faded (san-1076)", async ({ page }) => {
  await retiredAre(page, [SERVICE]);
  await page.goto("/producers.html");
  // The list load clears the search box: type only once it is shown.
  const list = page.locator("#services-list");
  await expect(list.locator(".animate-pulse")).toHaveCount(0);
  await expect(list).not.toContainText("Loading services");
  await page.locator("#service-search").fill(SERVICE);
  await expect(page.getByText(SERVICE, { exact: true })).toHaveCount(0);
  await page.locator("#show-retired").check();
  await expect(page).toHaveURL(/retired=1/);
  const card = page.locator('#services-list [data-retired="1"]');
  await expect(card).toContainText(SERVICE);
  await expect(card).toHaveClass(/opacity-50/);
  // The choice is kept in the address.
  await page.reload();
  await expect(page.locator("#show-retired")).toBeChecked();
});

test("the producer page retires and un-retires its system (san-1076)", async ({ page }) => {
  /** @type {string[]} */
  const calls = [];
  await onPath(page, `/admin/systems/${SERVICE}/retirement`, async (route) => {
    calls.push(route.request().method());
    await route.fulfill({ status: 200, contentType: "application/json", body: "{}" });
  });
  await page.goto(`/producers.html?service=${SERVICE}`);
  const live = page.locator('[data-retirement="live"] [data-retire-system="retire"]');
  await expect(live).toBeVisible({ timeout: 10000 });
  await retiredAre(page, [SERVICE]);
  await live.click();
  await expect(page.locator('[data-retirement="retired"]')).toContainText("is retired");
  await page.locator('[data-retire-system="unretire"]').click();
  await expect.poll(() => calls).toEqual(["POST", "DELETE"]);
});
