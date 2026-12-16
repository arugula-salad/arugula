// The rail's top is the active team's (Arugula #2188): in Arugula's mark's
// place, the team's avatar (in Personal, the project's), whose menu
// switches team or project; under it, the marks of that team's projects
// only; and the rail wears its identity color, its places' words still AA
// on it in dark and light. On the app's frame's fixture page
// (app-frame-page.tsx), with two teams and Personal.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

// Chrome counts a page a route fulfils as public: let it reach the daemon on loopback.
test.use({ permissions: ["local-network-access"], viewport: { width: 1280, height: 800 } });

const ARUGULA = "prj_aaaa0002";
const SEEDS = "prj_aaaa0004";
const DEFAULT = "prj_aaaa0001";

const team = (id: string, name: string, role: string) => ({ id, name, role, members: [{ account: "acct_a", name: "Sam", role }] });
// Each team and Personal's project wear a different identity color (identity.ts: tm_1 5, tm_2 1, prj_aaaa0001 4).
const PROJECTS = [
  { id: DEFAULT, name: "Default", owner: { kind: "personal" }, team: null },
  { id: ARUGULA, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Arugula team" }, team: team("tm_1", "Arugula team", "owner") },
  { id: "prj_aaaa0003", name: "Site", owner: { kind: "team", id: "tm_1", name: "Arugula team" }, team: null },
  { id: SEEDS, name: "Seeds", owner: { kind: "team", id: "tm_2", name: "Garden team" }, team: team("tm_2", "Garden team", "editor") },
];

async function openApp(page: Page, path: string) {
  await reset(page);
  await page.addInitScript((list) => void ((window as unknown as { __projectList: unknown[] }).__projectList = list), PROJECTS);
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/p\/prj_/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
}

const brand = (page: Page) => page.locator("[data-rail] [data-rail-brand]");
const marks = (page: Page) => page.locator("[data-rail] [data-project-mark]").evaluateAll((els) => els.map((e) => e.getAttribute("data-project-mark")));
const railColor = (page: Page) => page.locator("[data-rail]").evaluate((e) => getComputedStyle(e).backgroundColor);

/** The worst contrast of the rail's places' words on the rail: its wash
 * over the page's surface (WCAG's ratio, the canvas compositing the
 * computed colors, color-mix's included; the place's 7% glow left out). */
const worstContrast = (page: Page) =>
  page.locator("[data-rail]").evaluate((rail) => {
    const rgb = (...layers: string[]): number[] => {
      const ctx = document.createElement("canvas").getContext("2d")!;
      for (const c of layers) {
        ctx.fillStyle = c;
        ctx.fillRect(0, 0, 1, 1);
      }
      return [...ctx.getImageData(0, 0, 1, 1).data].slice(0, 3);
    };
    const lum = (...layers: string[]) => {
      const [r, g, b] = rgb(...layers).map((v) => {
        const s = v / 255;
        return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
    };
    const surface = getComputedStyle(rail.closest(".platform")!).backgroundColor;
    const wash = getComputedStyle(rail).backgroundColor;
    const bg = lum(surface, wash);
    const words = [...rail.querySelectorAll<HTMLElement>(".k-rail-place:not([aria-current]) [data-rail-label]")];
    return Math.min(
      ...words.map((w) => {
        const fg = lum(surface, wash, getComputedStyle(w).color);
        return (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05);
      }),
    );
  });

for (const theme of ["dark", "light"] as const) {
  test(`switching teams moves the avatar, its menu, the picker and the rail's color (${theme})`, async ({ page }, info) => {
    await page.addInitScript((theme) => localStorage.setItem("arugula-appearance", JSON.stringify({ theme, preset: "arugula", light: null, warmth: 0, depth: 0 })), theme);
    await openApp(page, `/p/${ARUGULA}/boards`);
    await expect(page.locator("html")).toHaveAttribute("data-scheme", theme);

    // The Arugula team's: its avatar where Arugula's mark was, its two projects' marks, its color.
    await expect(brand(page)).toHaveAttribute("data-rail-team", "tm_1");
    await expect(brand(page)).toHaveAccessibleName("Arugula team: switch team or project");
    await expect(brand(page)).toHaveText("AT");
    await expect.poll(() => marks(page)).toEqual([ARUGULA, "prj_aaaa0003"]);
    await expect(page.locator("[data-rail]")).toHaveAttribute("data-rail-tint", "tm_1");
    const arugula = await railColor(page);
    expect(await worstContrast(page)).toBeGreaterThanOrEqual(4.5);
    await page.screenshot({ path: info.outputPath(`rail-arugula-team-${theme}.png`) });

    // Its menu: every team, this one current, then this team's projects, all projects and home.
    await brand(page).click();
    const menu = page.locator("[data-team-menu]");
    await expect(menu).toBeVisible();
    await expect(brand(page)).toHaveAttribute("aria-expanded", "true");
    await expect(menu.locator("[data-switch-team]")).toHaveText([/Personal/, /Arugula team/, /Garden team/]);
    await expect(menu.locator('[data-switch-team="tm_1"]')).toHaveAttribute("aria-current", "true");
    await expect(menu.locator("[data-switch-project]")).toHaveText([/Arugula/, /Site/]);
    await expect(menu.locator("[data-switch-all]")).toBeVisible();
    // New team…, where you'd look for one (Arugula #2335), with what a team gives as its tooltip.
    await expect(menu.locator("[data-switch-new-team]")).toHaveText("New team…");
    await page.screenshot({ path: info.outputPath(`team-menu-${theme}.png`) });

    // To the Garden team: its project, its avatar, only its project's mark, another color.
    await menu.locator('[data-switch-team="tm_2"]').click();
    await expect(page).toHaveURL(new RegExp(`/p/${SEEDS}`));
    await expect(menu).toHaveCount(0);
    await expect(brand(page)).toHaveAttribute("data-rail-team", "tm_2");
    await expect(brand(page)).toHaveText("GT");
    await expect.poll(() => marks(page)).toEqual([SEEDS]);
    await expect(page.locator("[data-rail]")).toHaveAttribute("data-rail-tint", "tm_2");
    await expect.poll(() => railColor(page)).not.toBe(arugula);
    expect(await worstContrast(page)).toBeGreaterThanOrEqual(4.5);
    await page.screenshot({ path: info.outputPath(`rail-garden-team-${theme}.png`) });

    // To Personal: no team, so the project's own avatar and color.
    await brand(page).click();
    await page.locator('[data-team-menu] [data-switch-team="personal"]').click();
    await expect(page).toHaveURL(new RegExp(`/p/${DEFAULT}`));
    await expect(brand(page)).toHaveAttribute("data-rail-team", DEFAULT);
    await expect(brand(page)).toHaveAccessibleName("Default: switch team or project");
    await expect.poll(() => marks(page)).toEqual([DEFAULT]);
    await expect(page.locator("[data-rail]")).toHaveAttribute("data-rail-tint", DEFAULT);
    expect(await worstContrast(page)).toBeGreaterThanOrEqual(4.5);

    // All projects… still lists every team's.
    await brand(page).click();
    await page.locator("[data-team-menu] [data-switch-all]").click();
    await expect(page.locator("[data-goto=projects]")).toBeVisible();
  });
}

test("Personal alone: the team menu offers New team…, which asks for a name (Arugula #2335)", async ({ page }) => {
  await reset(page);
  await page.addInitScript((list) => void ((window as unknown as { __projectList: unknown[] }).__projectList = list), [PROJECTS[0]]);
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/p\/prj_/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${DEFAULT}/boards`);
  await brand(page).click();
  const menu = page.locator("[data-team-menu]");
  await expect(menu.locator("[data-switch-team]")).toHaveText([/Personal/]);
  await menu.locator("[data-switch-new-team]").click();
  const dialog = page.locator("[data-new-team]");
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("A team shares projects, boards, chat and machines with people you invite.");
  await expect(dialog.locator("[data-new-team-name]")).toBeFocused();
});
