// An embed block (#1801): a Google Doc or Sheet in a sandboxed frame on
// Google's own origin, with our chrome naming the domain. Google is stood
// in for by a fixture page routed here (CI can't count on reaching it), so
// what's checked is ours: which URL the frame loads, that no cookie or
// referrer goes with it, its sandbox, and that any other URL is refused.

import { expect, test, type Page } from "@playwright/test";
import { paneEl, panes, reset, closeContexts } from "./helpers";

test.afterAll(closeContexts);

const ID = "1AbC_dEf-0123456789xyz";

/** Google, as a fixture: each request it gets, and a page naming its path. */
async function fakeGoogle(page: Page) {
  const asked: { url: string; headers: Record<string, string> }[] = [];
  await page.route("https://docs.google.com/**", (r) => {
    asked.push({ url: r.request().url(), headers: r.request().headers() });
    const path = new URL(r.request().url()).pathname;
    // What cookies the page sees: a credentialless frame's jar is its own, empty one.
    const body = `<title>Fixture</title><h1 id="h">google ${path}</h1><p id="c"></p><script>document.getElementById("c").textContent = document.cookie || "none";</script>`;
    return r.fulfill({ contentType: "text/html", body });
  });
  // A session of the reader's on Google, which a credentialless frame mustn't send.
  await page.context().addCookies([{ name: "SID", value: "reader", domain: "docs.google.com", path: "/", secure: true, sameSite: "None" }]);
  return asked;
}

const openEmbed = (page: Page, url: string, from: number) =>
  page.evaluate(([url, from]) => window.__arugula.client.openBlock({ type: "embed", config: { url }, split: from, from_pane: from }), [url, from] as const);

test("a Google Doc and a Sheet show Google's read-only page, labelled, with nothing of the reader's sent", async ({ page, browserName }) => {
  const asked = await fakeGoogle(page);
  await reset(page);
  const [term] = await panes(page);

  const doc = await openEmbed(page, `https://docs.google.com/document/d/${ID}/edit#heading=h.1`, term);
  expect(doc).not.toBeNull();
  const pane = paneEl(page, doc!);
  await expect(page.frameLocator(`[data-pane="${doc}"] iframe`).locator("#h")).toHaveText(`google /document/d/${ID}/preview`);
  await expect(page.locator(`[data-pane-header="${doc}"] .pane-header-type`)).toHaveAttribute("aria-label", "embed");
  // Our chrome says whose page it is, and opens the document itself.
  await expect(pane.locator(".k-row-kind")).toHaveText("docs.google.com");
  await expect(pane.locator("[data-row-title]")).toHaveText("Google Docs");
  await expect(pane.locator("[data-embed-open]")).toHaveText(/Open in Google Docs/);
  const frame = pane.locator("iframe");
  await expect(frame).toHaveAttribute("sandbox", "allow-scripts allow-same-origin allow-popups allow-forms");
  await expect(frame).toHaveAttribute("referrerpolicy", "no-referrer");
  if (browserName === "chromium") expect(await frame.evaluate((f) => (f as HTMLIFrameElement & { credentialless: boolean }).credentialless)).toBe(true);
  const first = asked.find((a) => a.url.includes("/document/"))!;
  expect(first.headers["referer"]).toBeUndefined();
  // Chromium honours credentialless: the page sees none of the reader's Google cookies.
  if (browserName === "chromium") await expect(page.frameLocator(`[data-pane="${doc}"] iframe`).locator("#c")).toHaveText("none");
  expect(await page.evaluate((b) => window.__arugula.text(b), doc!)).toContain(`https://docs.google.com/document/d/${ID}/edit`);

  const sheet = await openEmbed(page, `https://docs.google.com/spreadsheets/d/${ID}/edit#gid=0`, term);
  await expect(page.frameLocator(`[data-pane="${sheet}"] iframe`).locator("#h")).toHaveText(`google /spreadsheets/d/${ID}/preview`);
  await expect(paneEl(page, sheet!).locator("[data-row-title]")).toHaveText("Google Sheets");
});

test("any other URL is refused, pointing at a browser block", async ({ page }) => {
  await reset(page);
  const [term] = await panes(page);
  expect(await openEmbed(page, "https://example.com/dash", term)).toBeNull();
  // The daemon's words, as the page shows them.
  expect(await page.evaluate(() => window.__arugula.client.error)).toContain("show kind port");
  await expect.poll(() => panes(page)).toEqual([term]);
});
