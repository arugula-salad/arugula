// Wins (Joy, #1688, shared/kit/win.ts): Needs you cleared to zero blooms
// and shimmers, and the marks go; a win waits while you type in a terminal
// and plays 2 seconds after the last key; Look's Motion switch, off, stays
// off across a reload and stops every animation, a win's too.
import { expect, test, type Page } from "@playwright/test";
import { closeLook, openLook, reset } from "./helpers";
import { overview, P, say } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

const APPROVAL = {
  id: "prp_win",
  kind: "approval",
  group: "decide",
  counts: true,
  title: "Start a worker on #12 on geek?",
  from: { name: "Chief of staff · Arugula" },
  subject: { type: "proposal", id: "prp_win", url: `/p/${P}/chat`, project: P },
  since: Date.now() - 60_000,
  answer: { via: "card", options: ["Start", "Not now"] },
};

async function needsAt(page: Page, count: string) {
  await expect(page.locator("[data-needs-list] [data-needs-count]").first()).toHaveText(count, { timeout: 15_000 });
}

test("Needs you cleared to zero blooms over its section, and the marks go", async ({ page }) => {
  await overview(page);
  await say(page, [APPROVAL]);
  await needsAt(page, "1");
  await say(page, []);
  await needsAt(page, "");
  await expect(page.locator(".k-bloom")).toHaveCount(1);
  await expect(page.locator(".k-shimmer")).toHaveCount(1);
  await expect(page.locator(".k-bloom, .k-shimmer")).toHaveCount(0, { timeout: 3000 });
});

test("typing in a terminal holds the win until 2 seconds after the last key", async ({ page }) => {
  await overview(page);
  await say(page, [APPROVAL]);
  await needsAt(page, "1");
  // A terminal's input, as xterm draws it.
  await page.evaluate(() => {
    const t = document.createElement("div");
    t.className = "xterm";
    t.innerHTML = "<textarea aria-label='Terminal input'></textarea>";
    document.body.append(t);
  });
  const term = page.getByLabel("Terminal input");
  await term.focus();
  await page.keyboard.type("ls");
  await say(page, []);
  await needsAt(page, "");
  // Held: nothing blooms while the keys come, nor just after.
  await page.keyboard.type(" -la");
  const last = Date.now();
  await page.waitForTimeout(1000);
  await expect(page.locator(".k-bloom")).toHaveCount(0);
  await expect(page.locator(".k-bloom")).toHaveCount(1, { timeout: 3000 });
  expect(Date.now() - last).toBeGreaterThanOrEqual(1900);
});

test("Motion off stays off across a reload, and a win then plays no animation at all", async ({ page }) => {
  await reset(page);
  const look = await openLook(page);
  const motion = look.locator("[data-motion-switch]");
  await expect(motion).toBeChecked();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "on");
  await motion.uncheck();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "off");
  await closeLook(page);
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "off");
  await expect((await openLook(page)).locator("[data-motion-switch]")).not.toBeChecked();
  await closeLook(page);

  // Off, on the Overview: Needs you cleared adds no marks and runs nothing.
  await overview(page);
  await expect(page.locator("html")).toHaveAttribute("data-motion", "off");
  await say(page, [APPROVAL]);
  await needsAt(page, "1");
  await say(page, []);
  await needsAt(page, "");
  await expect(page.locator(".k-bloom, .k-shimmer")).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
});
