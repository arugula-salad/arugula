// The app's frame (Arugula #989): the project-rooted rail (the project
// tile (Go to…'s projects), then a button per place: Overview, Boards, Docs,
// Machines, Chat, #1345), the path and the place's views in the bar, the
// machines inside the frame (a real pane of the suite's daemon, the
// Machines page (#1346), Swarm under the bar beside the rail, #1348), the shell's keys only on a
// machine's page, and on a phone the places in a bar along the bottom
// (Home, Boards, Chat and More, whose sheet has Docs, Machines, Running,
// Look and Settings, #1813) and the Inbox a bell in the top bar, with
// nothing wider than the phone (on its side, the places in a slim rail
// down the left, #1608); the
// Sessions page folded away (#1082), its old address on to Boards, and the
// Runs list's on to Running over Machines (Lift 6a). On a fixture
// page (app-frame-page.tsx) served on the daemon's origin; the hub's leg
// (tokens through the relay on the app's host) is the cloud's spec.
import { devices, expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { inProject, panes, reset, type as typeIn } from "./helpers";

const P = "prj_aaaa0002";

// A page a route fulfils has no address of its own, so Chrome counts it as
// public and won't let it reach the daemon on loopback without this.
test.use({ permissions: ["local-network-access"] });

/** A fresh pane on the daemon's own page, `typed` into it, then the app at `path(pane)`. */
async function openApp(page: Page, path: (pane: number) => string, typed?: string): Promise<number> {
  await reset(page);
  const [pane] = await panes(page);
  if (typed) await typeIn(page, pane, typed);
  await inProject(page, P, "Arugula");
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path(pane));
  return pane;
}

/** Put what's new in an issue's and a run's thread, and in a channel of the team's, in chat's rooms, as the stream would. */
async function seedThreads(page: Page) {
  // The page awaits its key before it renders, and chat's first ask (the fixture has no chat to
  // answer it) clears the rooms when it fails: seed after it.
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate((project) => {
    const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
    const room = (target: string, unread: number, mentions: number) => ({ id: `room_${target}`, kind: "object", team: null, name: target, machine: null, machine_name: null, target, project, with: null, others: [], private: false, last: 9, read: 0, unread, mentions, wants: unread, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true });
    const channel = { ...room("general", 2, 0), id: "room_general", kind: "channel", team: "tm_1", target: null, project: null };
    c.on = true;
    c.rooms = [room("iss_1", 2, 0), room("iss_2", 1, 0), room("run_1", 4, 1), channel];
    c.emit();
  }, P);
}

const rail = (page: Page, place: string) => page.locator(`[data-rail] [data-open-${place}]`);
const lit = (page: Page, place: string) => expect(rail(page, place)).toHaveAttribute("aria-current", "page");
/** A view in the bar's place (Arugula #1345). */
const view = (page: Page, key: string) => page.locator(`[data-platform-bar] [data-view-${key}]`);
/** The keys of the `data-<prefix>-…` hooks of `sel`'s children, in order. */
const hooks = (page: Page, sel: string, prefix: string) =>
  page.locator(sel).evaluateAll((els, pre) => els.map((e) => [...e.attributes].find((a) => a.name.startsWith(pre))?.name.slice(pre.length) ?? "").filter(Boolean), `data-${prefix}-`);
/** A place of More's sheet (Arugula #1813), from the phone's bar or its slim rail. */
async function fromMore(page: Page, item: "docs" | "machines" | "running" | "look" | "settings") {
  await page.locator("[data-phone-tabs] [data-tab-more], [data-phone-rail] [data-open-more]").first().click();
  await expect(page.locator(".menu.sheet")).toBeVisible();
  await page.locator(`.menu.sheet [data-more-${item}]`).click();
}
/** Which of the rail's places is lit: one at a time. */
async function onlyLit(page: Page, key: string) {
  await lit(page, key);
  await expect(page.locator("[data-rail] [aria-current=page]")).toHaveCount(1);
}

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test("the rail is a button per place, Inbox and Settings at its foot; the bar is the path and the place's views", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/boards`);
    // Your projects' marks (this one ringed; what's for you in it is on its Overview, #1617), the five
    // places, then the Inbox, Settings and you.
    const mark = page.locator("[data-rail] [data-project-switcher]");
    await expect(mark).toHaveAttribute("aria-label", /^Arugula: your projects$/);
    await expect(page.locator("[data-rail] [data-open-overview] [data-count]")).toHaveText("3");
    await expect(mark).toHaveAttribute("aria-current", "true");
    await expect(page.locator(`[data-rail] [data-project-mark="prj_aaaa0003"]`)).toBeVisible();
    expect(await hooks(page, "[data-rail] > *", "open")).toEqual(["overview", "boards", "docs", "machines", "chat", "inbox", "settings"]);
    await expect(page.locator("[data-rail] [data-open-plan], [data-rail] [data-open-build], [data-rail] [data-open-talk]")).toHaveCount(0);
    await onlyLit(page, "boards");
    await expect(page.locator("[data-rail] [data-signed-in-as]")).toBeVisible();
    // The path: the project, then the place.
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Boards/);
    // The project, first, opens Go to…'s projects (v6).
    await page.locator("[data-app-path] [data-path=project]").click();
    await expect(page.locator("[data-goto=projects]")).toBeVisible();
    await page.keyboard.press("Escape");
    // Boards has no views; Sessions folded into the boards' rows (#1082).
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("frame-boards.png") });
    // Each place is a button of the rail, lit where it is.
    await rail(page, "docs").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
    await onlyLit(page, "docs");
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    // The Overview's views: Overview, Swarm.
    await rail(page, "overview").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    await onlyLit(page, "overview");
    // No views of the Overview's own: Swarm went in Lift 6a.
    expect(await hooks(page, "[data-place-views=overview] > *", "view")).toEqual([]);
    await page.screenshot({ path: info.outputPath("frame-overview.png") });
    // An old link to Sessions goes on to Boards, in its place in the history.
    await page.goto(`/p/${P}/sessions?label=ui`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
    await onlyLit(page, "boards");
    await page.goBack();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    // Chat, with no views of its own.
    await rail(page, "chat").click();
    await expect(page).toHaveURL(/\/chat/);
    await onlyLit(page, "chat");
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    // The Inbox and Settings, at the foot.
    await rail(page, "inbox").click();
    await expect(page).toHaveURL(/\/inbox/);
    await onlyLit(page, "inbox");
    await rail(page, "settings").click();
    await expect(page).toHaveURL(/\/settings/);
    await onlyLit(page, "settings");
  });

  test("Machines lights on its page, the Runs list's and Build's old addresses, and Swarm's", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/boards`);
    // Machines opens on the Machines page, its one view Machines (no
    // Workspaces for a reader off the hosted list; no Runs, Lift 6a): a
    // lone view isn't drawn, the breadcrumb names it (Arugula #1718).
    await rail(page, "machines").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await onlyLit(page, "machines");
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await lit(page, "machines");
    await page.screenshot({ path: info.outputPath("frame-machines-views.png") });
    // The Runs list's old address is Running, over Machines; a spec's, Settings' Runs.
    await page.goto(`/p/${P}/runs`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines\\?running$`));
    await onlyLit(page, "machines");
    await expect(page.getByRole("dialog", { name: "Running" }).locator("[data-kit=sheet]")).toBeVisible();
    await page.goto(`/p/${P}/runs?spec=rsp_0123abcd`);
    await expect(page).toHaveURL(new RegExp(`/settings/project/${P}[^/]*/runs$`));
    // Build's old address goes on to the Machines page (#1346), lit as Machines.
    await page.goto(`/p/${P}/machines/panes`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await onlyLit(page, "machines");
    // Swarm's old address lands on Machines (Lift 6a).
    await page.goto(`/p/${P}/machines/swarm`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await onlyLit(page, "machines");
  });

  test("what's new in the issues' threads is a count on Boards (not Machines, Lift 3); chat's, on Chat (Arugula #1345)", async ({ page }) => {
    await openApp(page, () => `/p/${P}/machines`);
    await seedThreads(page);
    await expect(rail(page, "boards").locator("[data-count]")).toHaveText("3");
    await expect(rail(page, "machines").locator("[data-count]")).toHaveCount(0);
    await expect(rail(page, "docs").locator("[data-count]")).toHaveCount(0);
    await expect(rail(page, "chat").locator("[data-count]")).toHaveText("2");
  });

  test("All issues' path is Boards › All issues, Boards a link up; an issue's, All issues a link up too (Arugula #1387, Lift 5a)", async ({ page }) => {
    await openApp(page, () => `/p/${P}/issues`);
    await onlyLit(page, "boards");
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Boards\s*All issues$/);
    await expect(page.locator("[data-app-path] [data-path=boards]")).toHaveAttribute("href", new RegExp(`^/p/${P}[^/]*/boards$`));
    await expect(page.locator("[data-app-path] [data-path=issues]")).toHaveAttribute("aria-current", "page");
    await page.goto(`/p/${P}/issues/iss_0001`);
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Boards\s*All issues$/);
    await page.locator("[data-app-path] [data-path=issues]").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/issues$`));
    await page.locator("[data-app-path] [data-path=boards]").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Boards$/);
  });

  test("a team's defaults are a click from a project's setting that follows them (Arugula #1323)", async ({ page }) => {
    await openApp(page, () => `/p/${P}/boards`);
    // The rail's Settings is Settings' Project scope, at the project you're in (Arugula #1104).
    await rail(page, "settings").click();
    await expect(page).toHaveURL(new RegExp(`/settings/project/${P}[^/]*$`));
    await page.locator('[data-settings-row="agents"] button[aria-expanded]').first().click();
    const line = page.locator('[data-team-default="agents_model"]');
    await expect(line).toHaveText("Team default · follows Arugula team");
    const defaults = line.locator("[data-team-default-owner]");
    await expect(defaults).toHaveAttribute("href", /^\/settings\/team\/tm_1[^/]*\/defaults$/);
    await defaults.click();
    await expect(page.locator('[data-owner-settings="tm_1"] [data-settings-scopes] [data-tab="team"]')).toHaveAttribute("aria-selected", "true");
  });

  test("your picture's menu is your name, each of Settings' scopes, Send feedback… and Sign out; presence only while chat is on (Arugula #1079, Lift 7, Lift 6c)", async ({ page }) => {
    await openApp(page, () => `/p/${P}/boards`);
    await page.locator("[data-rail] [data-signed-in-as]").click();
    const items = page.locator(".menu-item");
    await expect(items).toHaveText(["Your settings", "Machine settings", "Project settings", "Team settings", "New team…", "Send feedback…", "Sign in as someone else", "Sign out"]);
    await expect(page.locator(".menu", { hasText: "Your presence" })).toHaveCount(0);
    await items.filter({ hasText: "Team settings" }).click();
    await expect(page).toHaveURL(/\/settings\/team\/tm_1[^/]*$/);
  });

  test("the project tile opens Go to…'s projects, each with what wants you there", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/boards`);
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Boards/);
    await page.screenshot({ path: info.outputPath("match-desktop-closed.png") });
    await page.locator("[data-rail] [data-project-switcher]").click();
    const sw = page.getByRole("dialog", { name: "Switch project" });
    await expect(sw).toBeVisible();
    await expect(sw.locator("[data-goto=projects]")).toBeVisible();
    // Each project where you left it; Arugula with what's for you there.
    await expect(sw.locator(`[data-command="project/${P}"]`)).toContainText("3 for you");
    await expect(sw.locator('[data-command="project/prj_aaaa0003"]')).not.toContainText("for you");
    await expect(sw.locator('[data-command="project/new"]')).toHaveText(/New project/);
    // Every project's list, which a phone has no rail mark for.
    await expect(sw.locator('[data-command="project/all"]')).toContainText("All projects");
    // Only projects: no places or boards.
    await expect(sw.locator('[data-command^="place/"], [data-command^="board/"]')).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("match-desktop-open.png") });
    // A row opens its project.
    await sw.locator('[data-command="project/prj_aaaa0003"]').click();
    await expect(page).toHaveURL(/\/p\/prj_aaaa0003[^/]*$/);
    // Your own project is named Default, and its address still says personal (Arugula #1165).
    await page.locator("[data-rail] [data-project-switcher]").click();
    await sw.locator('[data-command="project/prj_aaaa0001"]').click();
    await expect(page).toHaveURL(/\/p\/prj_aaaa0001-personal$/);
  });

  test("a pane opens on its machine's page inside the app, under Machines", async ({ page }, info) => {
    const pane = await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    const frame = page.locator("[data-platform-machines]");
    // One rail, the app's, with Machines lit.
    await expect(frame.locator("[data-rail]")).toHaveCount(1);
    await onlyLit(page, "machines");
    // The machine's page, as it ships, with no views bar of its own (Lift 6a):
    // the rail has the places, and Running is the top bar's.
    await expect(frame.locator(".app.ws")).toBeVisible();
    await expect(frame.locator("[data-machine-places]")).toHaveCount(0);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    // Typed in the app, run on the machine, drawn back in the app.
    await page.locator(`[data-pane="${pane}"]`).click();
    await page.keyboard.type("echo app-frame-$((6*7))\n");
    await expect.poll(() => page.evaluate((p) => (window as unknown as { __app: { text(p: number): string } }).__app.text(p), pane)).toContain("app-frame-42");
    await page.screenshot({ path: info.outputPath("frame-machine.png") });
    // Machines, from a machine's page, is the Machines page (Arugula #1346).
    await rail(page, "machines").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await expect(page.locator(`[data-machines-list] [data-panes-pane="${pane}"]`)).toBeVisible();
  });

  test("Machines opens on the Machines page: machines, their sessions, their panes (Arugula #1346)", async ({ page }, info) => {
    const pane = await openApp(page, () => `/p/${P}/boards`);
    await rail(page, "machines").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await onlyLit(page, "machines");
    await lit(page, "machines");
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Machines/);
    const list = page.locator("[data-machines-list]");
    // No machine's page leads: a section per machine, a card per session.
    await expect(page.locator("[data-platform-machines] .app.ws")).toHaveCount(0);
    const group = list.locator("[data-machines-group]");
    await expect(group).toHaveCount(1);
    await expect(group.locator("[data-machines-state]")).toHaveText(/online/i);
    await expect(group.locator("[data-machines-here]")).toHaveText("this computer");
    // A session is one row (Lift 6a): its link opens it at its last tab, this pane.
    const row = group.locator("[data-machines-session] [data-machines-session-link]").first();
    await expect(row).toBeVisible();
    await expect(list.locator("[data-machines-stats]")).toHaveText(/^1 machine · \d+ sessions? · \d+ panes?/);
    // No machine filter; Runs and Workspaces are the bar's (#1345).
    await expect(list.locator("[data-panes-machine], [data-machines-runs]")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("frame-machines.png") });
    // A row opens the pane on its machine's page, under Machines.
    await row.click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines(/[0-9a-f]+[^/?]*)?\\?pane=${pane}$`));
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await onlyLit(page, "machines");
  });


  test("on macOS a machine's page has one window-button strip: its bar is 28px down, not 56px (Arugula #1089)", async ({ page }) => {
    await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    const frame = page.locator("[data-platform-machines]");
    await expect(frame.locator(".app.ws [data-top]")).toBeVisible();
    await page.evaluate(() => { document.documentElement.dataset.desktop = "macos"; });
    expect((await frame.locator(".app.ws [data-top]").boundingBox())!.y).toBe(28);
    expect(await frame.locator(".app.ws").evaluate((el) => getComputedStyle(el, "::before").content)).toBe("none");
  });

  test("the Machines page is Machines', and a machine's name opens its machine", async ({ page }) => {
    await openApp(page, () => `/p/${P}/machines`);
    const list = page.locator("[data-machines-list]");
    await expect(list.locator("[data-machines-machine-link]")).toHaveCount(1);
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Machines/);
    await onlyLit(page, "machines");
    await lit(page, "machines");
    // A machine, from its name.
    await list.locator("[data-machines-machine-link]").click();
    await expect(page.locator("[data-platform-machines] .app.ws")).toBeVisible();
    // The rail's Machines, back to the Machines page.
    await rail(page, "machines").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await lit(page, "machines");
  });

});

test.describe("the shell's keys", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test("Go to… opens on every page; the panes' keys are the machine page's only", async ({ page }) => {
    await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    await expect(page.locator("[data-platform-machines] .app.ws")).toBeVisible();
    const goTo = page.locator("[data-goto]");
    // On the machine's page: its panes, as on the shell's page.
    await page.keyboard.press("Control+Shift+KeyK");
    await expect(goTo).toBeVisible();
    await expect(goTo.locator('[data-command^="Go/pane "]').first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(goTo).toHaveCount(0);
    // On to the Overview, by the rail: the same page, no reload.
    await rail(page, "overview").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    await expect(page.locator(".platform-main")).toBeVisible();
    // Go to… still: the project's places, no panes.
    await page.keyboard.press("Control+Shift+KeyK");
    await expect(goTo).toBeVisible();
    await expect(goTo.locator(`[data-command="place/${P}/boards"]`)).toBeVisible();
    await expect(goTo.locator('[data-command^="Go/pane "]')).toHaveCount(0);
    await page.keyboard.press("Escape");
    // A pane's key reaches the page as any key would: nothing takes it.
    await page.evaluate(() => addEventListener("keydown", (e) => ((window as unknown as { prevented: boolean }).prevented = e.defaultPrevented)));
    await page.keyboard.press("Control+Shift+Digit1");
    expect(await page.evaluate(() => (window as unknown as { prevented: boolean }).prevented)).toBe(false);
  });
});

test.describe("where you were", () => {
  // The daemon's own page (reset's) registers its worker, which would
  // answer `/` before the route that serves the app there.
  test.use({ viewport: { width: 1280, height: 800 }, serviceWorkers: "block" });

  test("opening the app lands on your last project's Overview (#1617); Go to… opens a project at your place in it", async ({ page }) => {
    await openApp(page, () => `/p/${P}/boards`);
    // The app's own `/`, too, from here on.
    const body = await fixturePage("./app-frame-page.tsx");
    await page.route(/^https?:\/\/[^/]+\/$/, (r) => r.fulfill({ contentType: "text/html", body }));
    await rail(page, "docs").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
    // Closing the page saves it; opening the app lands on that project's Overview, not there.
    await page.goto("/");
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    await lit(page, "overview");
    await rail(page, "docs").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
    await page.locator("[data-rail] [data-project-switcher]").click();
    await expect(page.locator(`[data-command="project/${P}"]`)).toContainText("Docs");
    await page.locator('[data-command="project/prj_aaaa0003"]').click();
    await expect(page).toHaveURL(/\/p\/prj_aaaa0003[^/]*$/);
    await page.locator("[data-rail] [data-project-switcher]").click();
    await page.locator(`[data-command="project/${P}"]`).click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
    // The shell's Projects (`/?back`) with the list as the last page isn't
    // the app opening: it stays on the list once your places have loaded
    // (Arugula #2394).
    await page.route(/^https?:\/\/[^/]+\/\?back$/, (r) => r.fulfill({ contentType: "text/html", body }));
    await page.evaluate(() => localStorage.setItem("arugula.platform-last-page", "/"));
    await page.goto("/?back");
    await expect(page.locator("[data-platform-home] [data-project]")).toHaveCount(3);
    await page.locator("[data-rail] [data-project-switcher]").click();
    await expect(page.locator(`[data-command="project/${P}"]`)).toContainText("Docs");
    await expect(page).toHaveURL(/^https?:\/\/[^/]+\/$/);
  });

  test("signed in for the first time, nothing kept: your one project's Overview; with several, the Projects list (#2077)", async ({ page }) => {
    await reset(page);
    const body = await fixturePage("./app-frame-page.tsx");
    await page.route(/^https?:\/\/[^/]+\/(p\/.*)?$/, (r) => r.fulfill({ contentType: "text/html", body }));
    // Several projects: the list stays.
    await page.goto("/");
    await expect(page.locator("[data-platform-home] [data-project]")).toHaveCount(3);
    await expect(page).toHaveURL(/^https?:\/\/[^/]+\/$/);
    // In a team already: no word about making one (Arugula #2335).
    await expect(page.locator("[data-home-teams]")).toHaveCount(0);
    // A new account's one project, its personal one: straight to its Overview,
    // even when the first answer lists none yet and it comes after.
    const personal = { id: "prj_aaaa0001", name: "Default", owner: { kind: "personal" }, team: null };
    await page.addInitScript(() => void ((window as unknown as { __projectList: unknown[] }).__projectList = []));
    await page.goto("/");
    await expect(page.locator("[data-platform-home]")).toBeVisible();
    await expect(page.locator("[data-platform-home] [data-project]")).toHaveCount(0);
    await page.evaluate((p) => {
      const w = window as unknown as { __projectList: unknown[]; __loadProjects(): Promise<void> };
      w.__projectList = [p];
      return w.__loadProjects();
    }, personal);
    await expect(page).toHaveURL(/\/p\/prj_aaaa0001[^/]*$/);
    await lit(page, "overview");
  });

  test("a machine page's Overview, nothing kept: your one project's, saying once what a project is; with several, the Projects list (#2162)", async ({ page }) => {
    await reset(page);
    const body = await fixturePage("./app-frame-page.tsx");
    // The daemon page's rail hands its Overview over as `/?to=projects`.
    await page.route(/^https?:\/\/[^/]+\/(p\/.*|\?to=(projects|boards))?$/, (r) => r.fulfill({ contentType: "text/html", body }));
    // Several projects: the list.
    await page.goto("/?to=projects");
    await expect(page).toHaveURL(/^https?:\/\/[^/]+\/$/);
    await expect(page.locator("[data-platform-home] [data-project]")).toHaveCount(3);
    // A new account's one project: its Overview, and the line about projects.
    const personal = { id: "prj_aaaa0001", name: "Default", owner: { kind: "personal" }, team: null };
    await page.addInitScript((p) => void ((window as unknown as { __projectList: unknown[] }).__projectList = [p]), personal);
    await page.evaluate(() => localStorage.removeItem("arugula.platform-active-project"));
    await page.goto("/?to=projects");
    await expect(page).toHaveURL(/\/p\/prj_aaaa0001[^/]*$/);
    await lit(page, "overview");
    await expect(page.locator("[data-ov-intro]")).toHaveText("A project holds your boards, Docs and the machines working on them.");
    // Said once: the next visit doesn't.
    await page.reload();
    await expect(page.locator("[data-ov-title]")).toBeVisible();
    await expect(page.locator("[data-ov-intro]")).toHaveCount(0);
    // Its other doors follow the same rule: Boards opens that project's.
    await page.evaluate(() => localStorage.removeItem("arugula.platform-active-project"));
    await page.goto("/?to=boards");
    await expect(page).toHaveURL(/\/p\/prj_aaaa0001[^/]*\/boards$/);
    await lit(page, "boards");
  });

  test("Machines marks the pane you had open last; it opens again, and a reload stays on it", async ({ page }) => {
    const pane = await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    const there = new RegExp(`/p/${P}[^/]*/machines(/[0-9a-f]+[^/?]*)?\\?pane=${pane}$`);
    await expect(page).toHaveURL(there);
    await rail(page, "overview").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    await expect(rail(page, "machines")).toHaveAttribute("href", new RegExp(`/p/${P}[^/]*/machines$`));
    await rail(page, "machines").click();
    const last = page.locator("[data-machines-list] [data-panes-last]");
    await expect(last).toHaveAttribute("data-panes-pane", String(pane));
    await expect(last).toContainText("where you were");
    await last.click();
    await expect(page).toHaveURL(there);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await page.reload();
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await expect(page).toHaveURL(there);
  });
});

test.describe("on a phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("the places are a bar along the bottom, Home · Boards · Chat · More; the top bar has the project, the place's views, the Inbox's bell and you", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/boards`);
    await expect(page.locator("[data-rail]")).toHaveCount(0);
    const tabs = page.locator("[data-phone-tabs]");
    await expect(tabs).toBeVisible();
    await expect.poll(() => hooks(page, "[data-phone-tabs] > *", "tab")).toEqual(["overview", "boards", "new", "chat", "more"]);
    await expect(tabs.locator("[data-tab-overview]")).toHaveText(/Home/);
    await expect(tabs.locator("[data-tab-boards]")).toHaveAttribute("aria-current", "page");
    await expect(tabs.locator("[aria-current=page]")).toHaveCount(1);
    await expect(page.locator("[data-platform-bar] [data-project-switcher]")).toContainText("Arugula");
    // The Inbox is a bell in the bar, with its count across your projects; Settings is under your picture.
    const bell = page.locator("[data-platform-bar] [data-phone-inbox]");
    await expect(bell).toBeVisible();
    await expect(bell.locator("[data-count]")).toHaveText("4");
    await expect(tabs.locator("[data-tab-inbox]")).toHaveCount(0);
    await expect(page.locator("[data-platform-bar] [data-signed-in-as]")).toBeVisible();
    // With no rail, the picture's menu has Settings' scopes, as a computer's does (Lift 7).
    await page.locator("[data-platform-bar] [data-signed-in-as]").click();
    await expect(page.locator(".menu-item").first()).toHaveText("Your settings");
    await page.keyboard.press("Escape");
    await expect(page.locator(".menu-item")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("frame-phone-boards.png") });
    // The project's name opens the same list.
    await page.locator("[data-platform-bar] [data-project-switcher]").click();
    await expect(page.locator(`[data-goto=projects] [data-command="project/${P}"]`)).toBeVisible();
    await page.screenshot({ path: info.outputPath("match-phone-open.png") });
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-goto]")).toHaveCount(0);
    // Each tab is its place. No Swarm on a phone's Overview, and no Deploys for v1 (Arugula #1078).
    await tabs.locator("[data-tab-overview]").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
    await expect(tabs.locator("[data-tab-overview]")).toHaveAttribute("aria-current", "page");
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await expect(view(page, "swarm")).toHaveCount(0);
    // Docs is More's, and More is lit there.
    await fromMore(page, "docs");
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
    await expect(tabs.locator("[data-tab-more]")).toHaveAttribute("aria-current", "page");
    await tabs.locator("[data-tab-chat]").click();
    await expect(page).toHaveURL(/\/chat/);
    await expect(tabs.locator("[data-tab-chat]")).toHaveAttribute("aria-current", "page");
    // Machines' views would be the top bar's, but its one view would only repeat the tab (Arugula #1620).
    await fromMore(page, "machines");
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await expect(tabs.locator("[data-tab-more]")).toHaveAttribute("aria-current", "page");
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("frame-phone-machines.png") });
    // The Inbox, by its bell: no tab lit.
    await bell.click();
    await expect(page).toHaveURL(/\/inbox/);
    await expect(bell).toHaveAttribute("aria-current", "page");
    await expect(tabs.locator("[aria-current=page]")).toHaveCount(0);
  });

  test("what's new in the issues' threads is a count on the Boards tab, none on More; chat's, on Chat; what's for you here, on Home", async ({ page }) => {
    await openApp(page, () => `/p/${P}`);
    await seedThreads(page);
    await expect(page.locator("[data-tab-boards] [data-count]")).toHaveText("3");
    await expect(page.locator("[data-tab-more] [data-count]")).toHaveCount(0);
    await expect(page.locator("[data-tab-chat] [data-count]")).toHaveText("2");
    await expect(page.locator("[data-tab-overview] [data-count]")).toHaveText("3");
  });

  test("More's Machines opens the Machines page; a row opens its pane", async ({ page }, info) => {
    const pane = await openApp(page, () => `/p/${P}/boards`);
    await fromMore(page, "machines");
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    const row = page.locator("[data-machines-list] [data-machines-session-link]").first();
    await expect(row).toBeVisible();
    await page.screenshot({ path: info.outputPath("frame-phone-panes.png") });
    await row.click();
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
  });

  test("Machines is one column, and a machine's name opens its machine", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/machines`);
    const row = page.locator("[data-machines-list] [data-machines-machine-link]");
    await expect(row).toHaveCount(1);
    await expect(page.locator("[data-machines-list] [data-machines-state]")).toHaveText(/online/i);
    await page.screenshot({ path: info.outputPath("app-frame-machines-phone.png") });
    await row.click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines(/[0-9a-f]{6,}|\\?machine=)`));
    await expect(page.locator("[data-machines-list]")).toHaveCount(0);
    await expect(page.locator("[data-platform-machines]")).toBeVisible();
  });

  test("a pane opens full screen with the machine's own header and key bar, and no places bar", async ({ page }, info) => {
    const pane = await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    await expect(page.locator("[data-rail]")).toHaveCount(0);
    await expect(page.locator("[data-phone-tabs]")).toHaveCount(0);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await page.screenshot({ path: info.outputPath("frame-phone-pane.png") });
  });
});

test.describe("at 390px", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  // Pick 15 (Arugula #1345): no page is wider than the phone.
  test("no page scrolls sideways", async ({ page }) => {
    const pane = await openApp(page, () => `/p/${P}`);
    const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    for (const path of ["", "/boards", "/docs", "/chat", "/machines", "/runs", `/machines?pane=${pane}`]) {
      await page.goto(`/p/${P}${path}`);
      await expect(page.locator(path.includes("pane=") ? `[data-pane="${pane}"]` : "[data-platform-bar]").first()).toBeVisible();
      expect(await sideways(), path || "/").toBeLessThanOrEqual(0);
    }
    // The Overview has no views on a phone; Swarm's old address is Machines (Lift 6a).
    await page.goto(`/p/${P}`);
    await expect(page.locator("[data-platform-bar]")).toBeVisible();
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await page.goto(`/p/${P}/machines/swarm`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    // The Inbox, by its bell; Settings, under your picture.
    await page.goto(`/p/${P}`);
    await page.locator("[data-phone-inbox]").click();
    await expect(page).toHaveURL(/\/inbox/);
    expect(await sideways(), "/inbox").toBeLessThanOrEqual(0);
    await page.locator("[data-platform-bar] [data-signed-in-as]").click();
    await page.locator(".menu-item", { hasText: "Your settings" }).click();
    await expect(page).toHaveURL(/\/settings/);
    expect(await sideways(), "/settings").toBeLessThanOrEqual(0);
  });

  // Arugula #1608: upright, the places are still the bar along the bottom.
  test("upright, the places are the bar along the bottom, all of it on the screen", async ({ page }) => {
    await openApp(page, () => `/p/${P}/boards`);
    await expect(page.locator("[data-rail], [data-phone-rail]")).toHaveCount(0);
    const tabs = page.locator("[data-phone-tabs]");
    await expect.poll(() => hooks(page, "[data-phone-tabs] > *", "tab")).toEqual(["overview", "boards", "new", "chat", "more"]);
    const box = (await tabs.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(844);
    expect(box.width).toBeLessThanOrEqual(390);
    await expect(page.locator("[data-platform-bar] [data-phone-inbox]")).toBeVisible();
  });
});

/** Every one of `sel`'s boxes inside the window. */
async function onScreen(page: Page, sel: string) {
  const out = await page.locator(sel).evaluateAll((els) =>
    els.filter((e) => {
      const r = e.getBoundingClientRect();
      return r.width === 0 || r.left < 0 || r.top < 0 || r.right > innerWidth || r.bottom > innerHeight;
    }).map((e) => e.outerHTML.slice(0, 80)),
  );
  expect(out, sel).toEqual([]);
}

// Arugula #1608: a phone on its side is still a phone. Its places are a slim
// rail down the left (no bottom bar, no computer's rail cut off at Machines);
// the top bar is the phone's, with the Inbox's bell.
test.describe("a phone on its side, at 844×390", () => {
  test.use({ viewport: { width: 844, height: 390 }, isMobile: true, hasTouch: true });

  test("the places are a slim rail down the left, each on the screen and each its place", async ({ page }, info) => {
    await openApp(page, () => `/p/${P}/boards`);
    await expect(page.locator("[data-rail]")).toHaveCount(0);
    await expect(page.locator("[data-phone-tabs]")).toHaveCount(0);
    const rail = page.locator("[data-phone-rail]");
    await expect(rail).toBeVisible();
    await expect.poll(() => hooks(page, "[data-phone-rail] > *", "open")).toEqual(["overview", "boards", "new", "chat", "more"]);
    const box = (await rail.boundingBox())!;
    expect(box.x).toBe(0);
    expect(box.width).toBeLessThanOrEqual(80);
    // Each place, label and all, inside the window: nothing cut off.
    await onScreen(page, "[data-phone-rail] .k-rail-place");
    await expect(rail.locator("[data-open-boards]")).toHaveAttribute("aria-current", "page");
    await expect(rail.locator("[aria-current=page]")).toHaveCount(1);
    // The top bar is the phone's: the project, the Inbox's bell and you, beside the rail.
    await expect(page.locator("[data-platform-bar] [data-project-switcher]")).toContainText("Arugula");
    await expect(page.locator("[data-platform-bar] [data-phone-inbox]")).toBeVisible();
    await onScreen(page, "[data-platform-bar] :is([data-project-switcher], [data-phone-inbox], [data-signed-in-as])");
    expect((await page.locator("[data-platform-bar]").boundingBox())!.x).toBeGreaterThanOrEqual(box.x + box.width - 1);
    // The phone's forms (#1550's data-phone, menu.tsx's sheet): the page, Go to…, and your menu a sheet on the screen.
    await expect(page.locator(".platform-main")).toHaveAttribute("data-phone", "");
    await page.locator("[data-platform-bar] [data-project-switcher]").tap();
    await expect(page.locator("[data-goto=projects]")).toHaveAttribute("data-phone", "");
    await page.keyboard.press("Escape");
    await page.locator("[data-platform-bar] [data-signed-in-as]").tap();
    await expect(page.locator(".menu.sheet")).toBeVisible();
    await onScreen(page, ".menu.sheet");
    await page.locator("[data-menu-backdrop]").tap({ position: { x: 400, y: 20 } });
    await expect(page.locator(".menu")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("frame-phone-side-boards.png") });
    const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    for (const [key, url] of [
      ["overview", new RegExp(`/p/${P}[^/]*$`)],
      ["docs", new RegExp(`/p/${P}[^/]*/docs$`)],
      ["chat", /\/chat/],
      ["machines", new RegExp(`/p/${P}[^/]*/machines$`)],
      ["boards", new RegExp(`/p/${P}[^/]*/boards$`)],
    ] as const) {
      // Docs and Machines are More's (Arugula #1813), and More is lit on them.
      const more = key === "docs" || key === "machines";
      if (more) await fromMore(page, key);
      else await rail.locator(`[data-open-${key}]`).tap();
      await expect(page).toHaveURL(url);
      await expect(rail.locator(`[data-open-${more ? "more" : key}]`)).toHaveAttribute("aria-current", "page");
      await onScreen(page, "[data-phone-rail] .k-rail-place");
      expect(await sideways(), key).toBeLessThanOrEqual(0);
    }
    await page.screenshot({ path: info.outputPath("frame-phone-side-machines.png") });
    // The Inbox, by its bell.
    await page.locator("[data-phone-inbox]").tap();
    await expect(page).toHaveURL(/\/inbox/);
    await expect(rail.locator("[aria-current=page]")).toHaveCount(0);
  });

  test("a pane keeps the slim rail beside it, and its key bar the bottom", async ({ page }, info) => {
    const pane = await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await expect(page.locator("[data-phone-tabs]")).toHaveCount(0);
    await onScreen(page, "[data-phone-rail] .k-rail-place");
    await page.screenshot({ path: info.outputPath("frame-phone-side-pane.png") });
  });
});

// A narrow window on a computer is a phone by its width, as before; a short
// wide one is a computer's (Arugula #1608: the side rule is a touch screen's).
test.describe("a short window on a computer", () => {
  test.use({ viewport: { width: 844, height: 390 } });

  test("keeps the computer's rail", async ({ page }) => {
    await openApp(page, () => `/p/${P}/boards`);
    await expect(page.locator("[data-rail]")).toBeVisible();
    await expect(page.locator("[data-phone-rail], [data-phone-tabs]")).toHaveCount(0);
    await page.locator("[data-rail] [data-signed-in-as]").click();
    await expect(page.locator(".menu")).toBeVisible();
    await expect(page.locator(".menu.sheet")).toHaveCount(0);
  });
});

test.describe("the Projects list in no team", () => {
  // As "where you were": the daemon's worker would answer `/` before the route.
  test.use({ viewport: { width: 1280, height: 800 }, serviceWorkers: "block" });

  test("the Projects list of someone in no team ends with one quiet New team… line (Arugula #2335)", async ({ page }) => {
    await reset(page);
    const mine = [
      { id: "prj_aaaa0001", name: "Default", owner: { kind: "personal" }, team: null },
      { id: "prj_aaaa0005", name: "Notes", owner: { kind: "personal" }, team: null },
    ];
    await page.addInitScript((list) => void ((window as unknown as { __projectList: unknown[] }).__projectList = list), mine);
    const body = await fixturePage("./app-frame-page.tsx");
    await page.route(/^https?:\/\/[^/]+\/(p\/.*)?$/, (r) => r.fulfill({ contentType: "text/html", body }));
    await page.goto("/");
    await expect(page.locator("[data-platform-home] [data-project]")).toHaveCount(2);
    const line = page.locator("[data-home-teams]");
    await expect(line).toHaveText("Working with others? A team shares projects, boards, chat and machines with people you invite. New team…");
    await line.locator("[data-home-new-team]").click();
    await expect(page.locator("[data-new-team]")).toBeVisible();
  });
});
