// The word about teams when a person reaches for someone else (Arugula
// #2335): Share on a Doc of their own, while they're in no team, says what
// a team is and offers New team…; answered either way it's seen for good
// (shared/seen), so Share goes as it was. Never with Tips off, never in a
// team. Chat's word for someone in no team ends with New team…. On #971's
// fixture page (move-to-project-page.tsx): the platform's answers are this
// spec's.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const ME = "prj_aaaa0001";
const SITE = "prj_aaaa0002";
const DOC = "pdc_aaaa0001";

const mine = { id: ME, name: "Default", owner: { kind: "personal" }, team: null };
const acme = { id: SITE, name: "Site", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } };

const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });

/** A Doc of Sam's own, open, with `projects` as the platform's list and `seen` as this browser's prefs. */
async function open(page: Page, { projects = [mine] as unknown[], seen = {} as Record<string, unknown>, at: path = `/p/${ME}/docs/${DOC}` } = {}) {
  const at = Date.now();
  const doc = { id: DOC, project: ME, title: "Launch plan", author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at };
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects, hosted: false }));
  await page.route(/\/api\/projects\/[^/]+\/docs$/, (r) => json(r, { project: ME, docs: [doc], writer: true }));
  await page.route(/\/api\/projects\/[^/]+\/docs\/pdc_[0-9a-f]+$/, (r) => json(r, { doc, sections: [{ id: "s1", heading: "Why", intent: "", body: "What it's for.", rev: 1 }], assets: [], writer: true, deleter: true, link: null }));
  await page.addInitScript((s) => {
    if (!localStorage.getItem("arugula.seen")) localStorage.setItem("arugula.seen", JSON.stringify(s));
  }, seen);
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
  if (path.includes("/docs/")) await expect(page.locator("[data-doc-copy-link]").first()).toBeVisible();
}

const share = (page: Page) => page.locator("[data-doc-share]");
const nudge = (page: Page) => page.locator("[data-team-nudge]");

test("in no team, Share on your own Doc says what a team is; Not now answers it for good", async ({ page }) => {
  await open(page);
  await share(page).first().click();
  await expect(nudge(page)).toContainText("Docs are shared by moving them into a team");
  await expect(nudge(page)).toContainText("A team shares projects, boards, chat and machines with people you invite.");
  await nudge(page).locator("[data-team-nudge-later]").click();
  await expect(nudge(page)).toHaveCount(0);
  // Answered: nowhere to share it, so no Share, as before; and it stays answered.
  await expect(share(page)).toHaveCount(0);
  expect(await page.evaluate(() => "seen:teams.nudge" in JSON.parse(localStorage.getItem("arugula.seen") ?? "{}"))).toBe(true);
  await page.reload();
  await expect(page.locator("[data-doc-copy-link]").first()).toBeVisible();
  await expect(share(page)).toHaveCount(0);
});

test("the nudge's New team… asks for the team's name", async ({ page }) => {
  await open(page);
  await share(page).first().click();
  await nudge(page).locator("[data-team-nudge-new]").click();
  await expect(nudge(page)).toHaveCount(0);
  await expect(page.locator("[data-new-team]")).toBeVisible();
  await expect(page.locator("[data-new-team-name]")).toBeFocused();
});

test("no nudge with Tips off, or once someone is in a team", async ({ page }) => {
  await open(page, { seen: { tips: false } });
  await expect(share(page)).toHaveCount(0);
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.evaluate(() => localStorage.removeItem("arugula.seen"));
  // In Acme: Share on your own Doc is Move to Acme, as it was.
  await open(page, { projects: [mine, acme] });
  await expect(share(page).first()).toHaveAttribute("title", "Move to Site");
  await share(page).first().click();
  await expect(nudge(page)).toHaveCount(0);
});

test("Chat, for someone in no team, ends its word with New team…", async ({ page }) => {
  await open(page, { at: `/p/${ME}/chat` });
  // Chat on, with no rooms: the word for someone in no team.
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on !== null);
  await page.evaluate(() => {
    const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
    c.on = true;
    c.rooms = [];
    c.emit();
  });
  const none = page.locator("[data-chat-no-team]");
  await expect(none).toContainText("Your machines' threads show here");
  await none.locator("[data-chat-new-team]").click();
  await expect(page.locator("[data-new-team]")).toBeVisible();
});
