// The display face's digits are Barlow Condensed's (Arugula #1741): Big
// Shoulders draws its 1 as a bar, so "v1" read "vl". One @font-face under
// the display family, digits only (kit/tokens.css): a title with digits
// loads it, its digits stand as tall as the caps, and they don't make the
// line taller. On the Doc phone page's fixture (doc-phone-page.tsx), dark and
// light. DIGITS_SHOTS=DIR keeps its pictures.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const ID = "pdc_aaaa0009";
const SHOTS = process.env.DIGITS_SHOTS;
const at = Date.now() - 3_600_000;

const projects = [{ id: P, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } }];
const view = {
  doc: { id: ID, project: P, title: "Launch v1: 4/10 shots", author: "acct_a", agent: { machine: "m_dust", machine_name: "dust", session: "docs-agent" }, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at },
  sections: [{ id: "s1", heading: "The decision", intent: "", body: "Digits from a face whose 1 has a flag.", rev: 1 }],
  assets: [],
  writer: true,
  deleter: true,
  link: null,
};

async function open(page: Page) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects, hosted: false }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}/boards$`), (r) => json(r, { boards: [] }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}$`), (r) => json(r, view));
  const body = await fixturePage("./doc-phone-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(`/p/${P}/docs/${ID}`);
  await expect(page.locator(".doc-page .doc-title")).toContainText("4/10");
  await page.evaluate(() => document.fonts.ready);
}

test("the display face's digits are Barlow Condensed's, as tall as its caps, dark and light", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 700 });
  for (const theme of ["dark", "light"]) {
    await page.addInitScript((t) => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: t, preset: "lagoon", light: null, warmth: 0, depth: 0 })), theme);
    await open(page);
    await expect(page.locator("html")).toHaveAttribute("data-scheme", theme);
    if (SHOTS) await page.locator(".doc-page .doc-title").screenshot({ path: `${SHOTS}/doc-title-${theme}.png` });

    const got = await page.evaluate(() => {
      const faces = [...document.fonts].filter((f) => f.family.replace(/"/g, "") === "Big Shoulders Display");
      const digits = faces.filter((f) => /U\+30-39/i.test(f.unicodeRange));
      const c = document.createElement("canvas").getContext("2d")!;
      c.font = `800 200px "Big Shoulders Display"`;
      const up = (s: string) => c.measureText(s).actualBoundingBoxAscent;
      const line = (s: string) => {
        const e = document.createElement("span");
        e.style.font = `800 64px/normal "Big Shoulders Display"`;
        e.textContent = s;
        document.body.append(e);
        const h = e.getBoundingClientRect().height;
        e.remove();
        return h;
      };
      return { letters: faces.length - digits.length, digits: digits.map((f) => f.status), cap: up("H"), four: up("4"), one: up("1"), lineLetters: line("LAUNCH"), lineDigits: line("4/10") };
    });
    // Letters stay Big Shoulders: the whole range, and the digits' face loaded for the title.
    expect(got.letters).toBeGreaterThan(0);
    expect(got.digits).toContain("loaded");
    expect(Math.abs(got.four - got.cap) / got.cap, `4 at ${got.four}, H at ${got.cap}`).toBeLessThan(0.03);
    expect(Math.abs(got.one - got.cap) / got.cap, `1 at ${got.one}, H at ${got.cap}`).toBeLessThan(0.03);
    expect(got.lineDigits).toBe(got.lineLetters);
  }
});
