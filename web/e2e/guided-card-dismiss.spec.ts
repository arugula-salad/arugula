// A guided session's card in Needs you (Arugula #2243) has Dismiss in
// every state (Arugula #2355): with no snags beside "Post the summary",
// with snags beside File and Not now. Dismiss answers it with nothing filed
// or posted, on a computer and on a phone. A control that doesn't offer
// Dismiss yet gets no Dismiss button.
import { devices, expect, test, type Page } from "@playwright/test";
import { ovView, overview, P, say } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

const row = (page: Page, id: string) => page.locator(`[data-need-item="${id}"]`);
const posted = (page: Page) => page.evaluate(() => (window as unknown as { __inboxPosted?: unknown[] }).__inboxPosted ?? []);

const step = { id: "1", title: "Sign in", state: "passed", spent_ms: 60_000 };
const mark = { seq: 4, step: "1", at: Date.now() - 60_000, offset_ms: 30_000 };
const snag = { id: "r4", kind: "snagged", title: "The button hides under the keyboard", words: "The button hides under the keyboard.", done_when: "The button shows above the keyboard.", marks: [mark] };

/** The Inbox's item for a guided session's card, with `rows`. */
const card = (id: string, rows: unknown[], options = ["Approve", "Deny", "Dismiss"]) => ({
  id,
  kind: "approval",
  group: "decide",
  counts: true,
  title: "Guided session: Onboarding",
  from: { name: "Guided session" },
  subject: { type: "proposal", id, url: `/p/${P}/chat`, project: P, room: "room_staff", seq: 3 },
  since: Date.now() - 60_000,
  answer: { via: "card", options },
  guided: {
    session: "gds_1",
    room: "room_call",
    title: "Onboarding",
    started_at: Date.now() - 600_000,
    ended_at: Date.now() - 60_000,
    summary: { passed: 1, snagged: rows.length, skipped: 0, not_run: 0, took_ms: 540_000, steps: [step] },
    rows,
    board: { id: "brd_1", title: "Onboarding" },
    boards: [{ id: "brd_1", title: "Onboarding" }],
  },
});

async function dismisses(page: Page) {
  await overview(page);
  await ovView(page, "Needs you");
  const clean = card("prp_clean", []);
  const snagged = card("prp_snags", [snag]);
  const older = card("prp_older", [], ["Approve", "Deny"]);
  await say(page, [clean, snagged, older]);

  // Control offers no Dismiss: no button for one.
  const o = row(page, older.id);
  await o.locator("button[aria-expanded]").first().click();
  await expect(o.getByRole("button", { name: "Post the summary" })).toBeVisible();
  await expect(o.getByRole("button", { name: "Dismiss" })).toHaveCount(0);

  // With snags: File, Not now and Dismiss.
  const s = row(page, snagged.id);
  await s.locator("button[aria-expanded]").first().click();
  await expect(s.locator("[data-guided-card]")).toBeVisible();
  await expect(s.locator("[data-guided-file]")).toBeVisible();
  await expect(s.getByRole("button", { name: "Not now" })).toBeVisible();
  await expect(s.getByRole("button", { name: "Dismiss" })).toBeVisible();

  // With no snags: Post the summary, and Dismiss beside it, which answers Dismiss.
  const c = row(page, clean.id);
  await c.locator("button[aria-expanded]").first().click();
  await expect(c.locator('[data-guided-rows="0"]')).toBeVisible();
  await expect(c.getByRole("button", { name: "Post the summary" })).toBeVisible();
  await c.getByRole("button", { name: "Dismiss" }).click();
  await expect.poll(() => posted(page)).toEqual([{ id: clean.id, choice: "Dismiss" }]);
  await expect(c).toContainText(/Dismissed by you/);
}

test("a guided session's card can be dismissed with or without snags (Arugula #2355)", async ({ page }) => {
  await dismisses(page);
});

test.describe("on a phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("a guided session's card can be dismissed with or without snags (Arugula #2355)", async ({ page }) => {
    await dismisses(page);
  });
});
