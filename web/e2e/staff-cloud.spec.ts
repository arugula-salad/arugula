// The chief of staff's Start when the reader's only machine is a Cloud
// workspace (Arugula #2198): picked, so Start goes, and asks it as it asks
// a laptop; paused, Wake it opens the workspace on control, which wakes it,
// and a box control won't wake says why. On the fixture page
// (staff-cloud-page.tsx); this spec plays control's routes.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

async function open(page: Page) {
  const body = await fixturePage("./staff-cloud-page.tsx");
  await page.route(/\/staff-cloud$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/staff-cloud");
}

test("a lone Cloud workspace is picked: Start asks for its grants, then starts the chief of staff on it", async ({ page }) => {
  const given: unknown[] = [];
  await page.route("**/api/grants", (r) => {
    if (r.request().method() !== "POST") return r.fulfill({ json: { grants: [] } });
    given.push(r.request().postDataJSON());
    return r.fulfill({ json: {} });
  });
  await page.route("**/api/chat/projects/prj_1/staff", (r) => r.fulfill({ status: 500, json: { error: "no hub here" } }));
  await open(page);
  await expect(page.locator("[data-ov-staff-machine-one]")).toHaveText("On ws (Cloud workspace)");
  const go = page.locator("[data-ov-staff-go]");
  await expect(go).toBeEnabled();
  await go.click();
  const card = page.locator('[data-ov-staff-grant="ws"]');
  await expect(card).toBeVisible();
  await card.locator("[data-ov-staff-allow]").click();
  await expect.poll(() => page.evaluate(() => window.__fx.asked)).toEqual([
    { host: "ws", method: "POST", path: "/api/mcp/call", body: { tool: "start_agent", arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project: "prj_1", prompt: "" }, client: "Overview" } },
  ]);
  expect(new Set(given.map((g) => (g as { daemon: string }).daemon))).toEqual(new Set(["m_ws"]));
});

test("a paused Cloud workspace says it's asleep, and Wake it wakes it; once it's up, Start", async ({ page }) => {
  const opened: string[] = [];
  await page.route("**/api/projects/prj_1/workspaces/hw_1", (r) => {
    opened.push(r.request().method());
    return r.fulfill({ json: { id: "hw_1", project: "prj_1", state: "paused", asked: "wake", error: null } });
  });
  await open(page);
  await page.evaluate(() => window.__fx.set("asleep"));
  const asleep = page.locator('[data-ov-staff-asleep="ws"]');
  await expect(asleep).toContainText("ws, your Cloud workspace, is asleep.");
  await expect(page.locator("[data-ov-staff-none]")).toHaveCount(0);
  await expect(page.locator("[data-ov-staff-go]")).toHaveCount(0);
  await asleep.locator("[data-ov-staff-wake]").click();
  await expect(asleep.locator("[data-ov-staff-wake]")).toHaveText("Waking…");
  await expect(asleep.locator("[data-ov-staff-wake]")).toBeDisabled();
  expect(opened).toEqual(["GET"]);
  // Its daemon back: the fleet has it connected, and it's Start's.
  await page.evaluate(() => window.__fx.set("connected"));
  await expect(asleep).toHaveCount(0);
  await expect(page.locator("[data-ov-staff-go]")).toBeEnabled();
});

test("a Cloud workspace control won't wake (its maker past their box-hours) says why, and Wake it is there again", async ({ page }) => {
  const why = "This cloud workspace can't start: the account that made it has used its 60 box-hours for this month.";
  await page.route("**/api/projects/prj_1/workspaces/hw_1", (r) => r.fulfill({ status: 402, json: { error: why } }));
  await open(page);
  await page.evaluate(() => window.__fx.set("asleep"));
  const asleep = page.locator('[data-ov-staff-asleep="ws"]');
  await asleep.locator("[data-ov-staff-wake]").click();
  await expect(asleep.locator("[data-ov-staff-wake-failed]")).toHaveText(why);
  await expect(asleep.locator("[data-ov-staff-wake]")).toHaveText("Wake it");
  await expect(asleep.locator("[data-ov-staff-wake]")).toBeEnabled();
});
