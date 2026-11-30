// Key chips under a finger (Arugula #1681): a touch-only device has no key
// to press, so no chip shows (the Overview, Chat, a board, Go to…) until a
// hardware keyboard's key is pressed (an iPad's), and then they all do. A
// key the on-screen keyboard sends into a field doesn't count. A computer
// shows them as before. One rule (shared/ui/keyboard.ts, style.css's
// `[data-key-chip]`), on the app's frame fixture (app-frame-page.tsx) with a
// board's answers made up here.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0d01";

const VIEW = {
  board: { id: B, project: P, title: "Product improvements", goal: "", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 0, total: 1, proven: 0, review: 0, doing: 0 }, lead: null },
  zones: (["next", "doing", "review", "done"] as const).map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane[0].toUpperCase() + lane.slice(1), kind: "lane", rows: [] })),
  groups: [],
  docs: [],
};

async function open(page: Page, path: string) {
  await reset(page);
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board] : [] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/projects/${P}/sessions/by-card`, (r) => r.fulfill({ json: { project: P, groups: [] } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/p/"), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
  await expect(page.locator("[data-platform-bar]")).toBeVisible();
}

const shown = (page: Page) => page.locator("[data-key-chip]:visible");

test.describe("on a phone", () => {
  test.use({ permissions: ["local-network-access"], viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  test("no key chips on the Overview, Chat, a board or Go to…", async ({ page }) => {
    await open(page, `/p/${P}`);
    await expect(page.locator("html")).toHaveAttribute("data-keys", "hidden");
    for (const path of ["", "/chat", `/boards/${B}`]) {
      await page.goto(`/p/${P}${path}`);
      await expect(page.locator("[data-platform-bar]")).toBeVisible();
      await expect(shown(page), path || "/").toHaveCount(0);
    }
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
    await page.locator("[data-platform-bar] [data-phone-goto]").tap();
    const goTo = page.locator("[data-goto]");
    await expect(goTo).toBeVisible();
    // Its chips are there, and hidden.
    await expect(goTo.locator("[data-key-chip]").first()).toBeAttached();
    await expect(shown(page)).toHaveCount(0);
    // A letter into its field is the on-screen keyboard's: still none.
    await page.keyboard.type("bo");
    await expect(page.locator("html")).toHaveAttribute("data-keys", "hidden");
    await expect(shown(page)).toHaveCount(0);
  });

  test("a hardware key brings the chips back, for the session", async ({ page }) => {
    await open(page, `/p/${P}/boards/${B}`);
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
    await expect(shown(page)).toHaveCount(0);
    // A key with nothing focused: a keyboard's, not the screen's.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Shift");
    await expect(page.locator("html")).not.toHaveAttribute("data-keys", /./);
    await page.locator("[data-platform-bar] [data-phone-goto]").tap();
    const goTo = page.locator("[data-goto]");
    await expect(goTo.locator(".k-goto-foot")).toBeVisible();
    await expect(goTo.locator(".k-goto-foot .k-kbd").first()).toBeVisible();
  });
});

test.describe("on a computer, at 1440×900", () => {
  test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

  test("key chips show as before, with no key pressed", async ({ page }) => {
    await open(page, `/p/${P}/boards/${B}`);
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
    await expect(page.locator("html")).not.toHaveAttribute("data-keys", /./);
    await expect(shown(page).first()).toBeVisible();
    await page.keyboard.press("Control+Shift+KeyK");
    await expect(page.locator("[data-goto] .k-goto-foot .k-kbd").first()).toBeVisible();
  });
});
