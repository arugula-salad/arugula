// A machine's settings in the app (Arugula #1107, Lift 7 #1487), at
// `/settings/machine/...`: Settings' Machine, a scope tab beside You, Project
// and Team (Arugula #2186), which a machine's menu's Settings… opens at the
// machine it shows. Four sections in one list, a kit row each saying
// what's set and opening in place at its address (none open until the
// address names one). Access and sharing (who reaches it, Guest SSH access,
// Remote typing, read-only, who reached it through Arugula cloud) and
// Agents (its agents' grants, one editable part per machine, and its
// permission rules), then its name and Advanced (usage and crash reports,
// developer settings, removing arugula.nvim). The machine's own are read
// from it through the app's client to it. A machine the app can't reach
// says so in its rows, and in one note over each section, its parts dimmed
// under it (Arugula #1314). On the app frame's fixture page
// (app-frame-page.tsx), served on the suite daemon's origin, which stands
// for the machine `SUITE`; the platform's grants and the hub's rename are
// this spec's. Who reached it through Arugula cloud and the machine's old
// addresses on control's `#settings` are here too (Arugula #1110).
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { panes, reset } from "./helpers";

const SUITE = "5e771e0000000001";
const AWAY = "0ff11e0000000002";
const P = "prj_aaaa0002";

// A page a route fulfils has no address of its own, so Chrome counts it as
// public and won't let it reach the daemon on loopback without this.
test.use({ permissions: ["local-network-access"], viewport: { width: 1280, height: 900 } });

type Grant = { id: string; subject: { kind: string; id: string; name: string }; power: string; scope: { kind: string; id: string; name?: string }; live: boolean };

/** The app's Settings at `path`, with the platform's grants (every machine
 * of yours has `cloud.drive`) and the hub's rename answered here. */
async function open(page: Page, path: string, renames: boolean) {
  const names: Record<string, string> = { [SUITE]: "studio-mini", [AWAY]: "zoo-box" };
  const grants: Grant[] = Object.entries(names).map(([id, name]) => ({ id: `g_${id}`, subject: { kind: "daemon", id, name }, power: "cloud.drive", scope: { kind: "account", id: "acct_a" }, live: true }));
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\/grants$/, async (r) => {
    if (r.request().method() === "POST") {
      const b = r.request().postDataJSON() as { daemon: string; power: string; scope: { kind: string; id?: string } };
      grants.push({ id: `g_${grants.length}`, subject: { kind: "daemon", id: b.daemon, name: names[b.daemon] }, power: b.power, scope: { kind: b.scope.kind, id: b.scope.id ?? "acct_a" }, live: true });
      return json(r, {});
    }
    return json(r, { grants: grants.map((g) => ({ ...g, subject: { ...g.subject, name: names[g.subject.id] } })) });
  });
  // The hub's rename, or (as on the app's host today) a bare 404.
  await page.route(/\/api\/daemons\/[0-9a-f]+\/name$/, async (r) => {
    if (!renames) return r.fulfill({ status: 404, body: "" });
    const id = /daemons\/([0-9a-f]+)\//.exec(r.request().url())![1];
    const was = names[id];
    names[id] = (r.request().postDataJSON() as { name: string }).name;
    return json(r, { id, name: names[id], was });
  });
  const body = await fixturePage("./app-frame-page.tsx");
  // Settings, and a project's machines (whose machine page has the shell's own places).
  await page.route(/\/(settings|p\/)/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

const row = (page: Page, id: string) => page.locator(`[data-settings-row="${id}"]`);
/** A row's line: a click opens it, or closes it where it's open. */
const line = (page: Page, id: string) => row(page, id).locator(":scope > button[aria-expanded]");
/** Another section, with one open: from the list of its sections beside it (Arugula #2467), where the rest of the rows are hidden; at a stacked window's width (the suite's 1000) the list is its strip, opened first. */
async function pick(page: Page, id: string) {
  const strip = page.locator('[data-work-list-of="settings"] [data-work-strip]');
  if (await strip.isVisible()) await strip.click();
  await page.locator(`[data-work-list-of="settings"] [data-work-row="${id}"] > .k-row-line`).click();
}
/** What a row says is set. */
const said = (page: Page, id: string) => expect(row(page, id));
const section = (page: Page, id: string) => page.locator(`[data-settings-section="${id}"]`);
const tab = (page: Page, id: string) => page.locator(`[data-settings-scopes] [data-tab="${id}"]`);
const part = (page: Page, id: string) => page.locator(`[data-settings-part="${id}"]`);

test("a machine's own settings, its agents' grants and its name, each a row with what's set", async ({ page }) => {
  await open(page, "/settings/machine", true);
  // The first machine, picked.
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(page.locator('[data-settings-pick="machine"]')).toHaveValue(SUITE);
  // Settings' Machine scope, in the one page's tabs (Arugula #2186).
  await expect(page.locator("h1")).toHaveText("Settings");
  await expect(tab(page, "machine")).toHaveAttribute("aria-selected", "true");
  // Four, in one list, none open.
  await expect(page.locator("[data-settings-row] > button [data-row-title]")).toHaveText([/^Access and sharing/, /^Agents/, /^Name/, /^Advanced/]);
  await expect(page.locator('[data-settings-row] > button[aria-expanded="true"]')).toHaveCount(0);
  // What's set, read from the machine: each part's, in a line.
  const S = "data-settings-summary";
  await said(page, "access").toHaveAttribute(S, /^(Only you|You \+ .+) · Guest SSH (on|off)/);
  await said(page, "agents").toHaveAttribute(S, /^No grants yet · (No rules yet|\d+ rules?) · (None yet|\d+ set up)$/);
  await said(page, "advanced").toHaveAttribute(S, /^(On|Off|Off on this machine|Not answered yet) · (All off|\d+ of \d+ on)$/);
  await said(page, "name").toHaveAttribute(S, "studio-mini");
  await expect(section(page, "access")).toBeHidden();
  await line(page, "access").click();
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/access$`));
  await expect(section(page, "access")).toBeVisible();
  await expect(part(page, "who").locator("[data-access-kind]")).toBeVisible();
  await expect(section(page, "access").locator("[data-settings-part]")).toHaveText([/^Who can reach it/, /^Guest SSH access/, /^Remote typing/, /^Remote sessions/]);
  // Remote typing: the machine menu's read-only row, with the line on the machine that changes it.
  const typing = part(page, "remote-typing");
  await expect(typing).toHaveAttribute("data-remote-typing", /^(on|off)$/);
  await expect(typing).toContainText("read-only");
  await expect(typing.locator("code")).toHaveText(/^arugulad sharing remote-input (on|off)$/);
  await expect(typing.locator("input, button")).toHaveCount(0);

  // Guest SSH: the dialog's switch, here; its row follows.
  const was = await row(page, "access").getAttribute(S);
  const ssh = part(page, "guest-ssh").locator("[data-sharing-guest-ssh]");
  const on = await ssh.isChecked();
  await ssh.click();
  await said(page, "access").toHaveAttribute(S, new RegExp(on ? "Guest SSH off" : "Guest SSH on"));
  await ssh.click();
  await said(page, "access").toHaveAttribute(S, was!);

  // Advanced: its reports and developer settings.
  await pick(page, "advanced");
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/advanced$`));
  await expect(section(page, "access")).toBeHidden();
  await expect(section(page, "advanced").locator("[data-settings-part]")).toHaveText([/^Usage and crash reports/, /^Developer settings/, /^Remove arugula.nvim/]);
  await expect(part(page, "developer").locator("[data-flag]").first()).toBeVisible();
  // Remove arugula.nvim, which was the machine menu's alone: it says what it did, in place.
  await part(page, "nvim").locator("[data-nvim-remove]").click();
  await expect(part(page, "nvim").locator("[data-nvim-removed]")).toHaveText(/^(No copy of arugula.nvim that Arugula installed is on this machine|Removed arugula.nvim from .+)$/);

  // Agents: its grants, a row per project and your DMs, then its permission rules; a switch gives, and the row says so.
  await pick(page, "agents");
  await expect(section(page, "agents")).toBeVisible();
  await expect(section(page, "agents").locator("[data-settings-part]")).toHaveText([/^Agents' grants/, /^Permission rules/, /^ACP agents/]);
  const grants = part(page, "grants");
  await expect(grants.locator("tbody tr")).toHaveCount(4);
  await grants.locator(`[data-agent-cell="${SUITE}/${P}/threads"]`).click();
  await said(page, "agents").toHaveAttribute(S, /^1 project · /);
  await expect(grants.locator(`[data-agent-cell="${SUITE}/${P}/threads"]`)).toBeChecked();

  // Its name, on Arugula cloud.
  await pick(page, "name");
  await section(page, "name").locator("[data-machine-rename-name]").fill("studio-mini-2");
  await section(page, "name").locator("[data-machine-rename]").click();
  await said(page, "name").toHaveAttribute(S, "studio-mini-2");
  // The open one's line closes it, back at the machine's address.
  await line(page, "name").click();
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(section(page, "name")).toBeHidden();
  await expect(page.locator('[data-settings-pick="machine"] option:checked')).toHaveText("studio-mini-2");
});

test("a machine the app can't reach explains itself in place, its parts dimmed; its grants and name are Arugula cloud's", async ({ page }) => {
  // Arugula cloud that fails a rename: a bare 404.
  await open(page, `/settings/machine/${AWAY}`, false);
  const S = "data-settings-summary";
  for (const id of ["access", "advanced"]) await said(page, id).toHaveAttribute(S, "Can't reach it from here");
  await line(page, "access").click();
  await expect(section(page, "access")).toBeVisible();
  // One note over the section: why, and what to do. No way off to the machine's page.
  const note = section(page, "access").locator("[data-machine-away]");
  await expect(note).toHaveCount(1);
  await expect(note).toContainText("Can't reach zoo-box from here");
  await expect(page.locator('[data-settings-control="machine"], [data-machine-settings-open]')).toHaveCount(0);
  await expect(page.getByText("Open zoo-box's page")).toHaveCount(0);
  // Its parts stand, dimmed, with nothing to press.
  const dimmed = section(page, "access").locator("[data-machine-away-parts]");
  await expect(dimmed).toHaveAttribute("inert", "");
  await expect(dimmed.locator("[data-settings-part]")).toHaveText(["Who can reach it", "Guest SSH access", "Remote typing", "Remote sessions"]);
  await pick(page, "advanced");
  await expect(section(page, "advanced").locator("[data-machine-away]")).toContainText("Can't reach zoo-box from here");
  await expect(section(page, "advanced").locator("[data-machine-away-parts] [data-settings-part]")).toHaveText(["Usage and crash reports", "Developer settings", "Remove arugula.nvim"]);
  // Agents: its grants work as usual; its permission rules are the machine's, dimmed.
  await said(page, "agents").toHaveAttribute(S, "No grants yet");
  await pick(page, "agents");
  await expect(section(page, "agents").locator("[data-machine-away]")).toContainText("grants are Arugula cloud's");
  await expect(part(page, "grants").locator("tbody tr")).toHaveCount(4);
  await expect(section(page, "agents").locator("[data-machine-away-parts] [data-settings-part]")).toHaveText(["Permission rules", "ACP agents"]);
  await pick(page, "name");
  await section(page, "name").locator("[data-machine-rename-name]").fill("near-box");
  await section(page, "name").locator("[data-machine-rename]").click();
  // It says so, with no ↗ row to control's page in its place.
  await expect(section(page, "name")).toContainText("Request failed (404)");
  await expect(section(page, "name").locator("[data-settings-control]")).toHaveCount(0);
  await said(page, "name").toHaveAttribute(S, "zoo-box");
});

// Arugula #1598: the ACP agents an approval card may start, by name.
test("ACP agents set up on a machine are listed, added by name and command, refused when they're not a slug, and removed", async ({ page }) => {
  await open(page, `/settings/machine/${SUITE}/agents`, false);
  const acp = part(page, "acp-agents");
  await expect(acp).toBeVisible();
  await expect(acp).toContainText("No ACP agents set up yet");
  await acp.locator('input[name="acp-name"]').fill("gemini");
  await acp.locator('input[name="acp-command"]').fill("gemini --acp");
  await acp.locator("[data-acp-agent-add]").click();
  const gemini = acp.locator('[data-acp-agent="gemini"]');
  await expect(gemini).toContainText("gemini --acp");
  await said(page, "agents").toHaveAttribute("data-settings-summary", /· 1 set up$/);
  // Not a slug, or a name that's already one: the daemon's word, in place.
  await acp.locator('input[name="acp-name"]').fill("codex");
  await acp.locator('input[name="acp-command"]').fill("x");
  await acp.locator("[data-acp-agent-add]").click();
  await expect(acp.locator("[data-acp-agent-error]")).toContainText("already an agent");
  await expect(acp.locator("[data-acp-agent]")).toHaveCount(1);
  await gemini.locator("[data-acp-agent-remove]").click();
  await expect(acp.locator("[data-acp-agent]")).toHaveCount(0);
  await expect(acp).toContainText("No ACP agents set up yet");
});

test("the old address of Agents on your machines opens the first machine's Agents", async ({ page }) => {
  await open(page, "/settings#agents", false);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/agents$`));
  await expect(part(page, "grants")).toBeVisible();
});

test("a machine's sections from before the four land on the one holding each", async ({ page }) => {
  await open(page, `/settings/machine/${SUITE}/guest-ssh`, false);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/access$`));
  await expect(part(page, "guest-ssh")).toBeVisible();
  for (const [old, now, holds] of [
    ["rules", "agents", "rules"],
    ["reports", "advanced", "reports"],
    ["developer", "advanced", "developer"],
  ]) {
    await page.goto(`/settings/machine/${SUITE}/${old}`);
    await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/${now}$`));
    await expect(part(page, holds)).toBeVisible();
  }
});

// Arugula #1110: what was a section of control's `#settings`.
test("who reached the machine through Arugula cloud is a part of Access and sharing, saying how many in its row", async ({ page }) => {
  const now = Date.now();
  await page.route("**/api/remote-sessions", (r) =>
    r.fulfill({
      json: {
        remote_input: false,
        sessions: [
          { account: "a2", name: "lee", role: "viewer", path: "relay", by: "token", opened_ms: now - 60_000, open: true },
          { account: "a1", name: "sam", role: "editor", path: "relay", by: "token", opened_ms: now - 7_200_000, closed_ms: now - 6_480_000, open: false },
        ],
      },
    }),
  );
  await open(page, `/settings/machine/${SUITE}/remote-sessions`, false);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/access$`));
  await said(page, "access").toHaveAttribute("data-settings-summary", /2 sessions, 1 open/);
  await expect(part(page, "remote-sessions").locator("[data-remote-session]")).toHaveCount(2);
  // Whether they may type is Remote typing's to say, beside it.
  await expect(part(page, "remote-sessions").locator("[data-remote-input]")).toHaveCount(0);
  await expect(part(page, "remote-typing")).toBeVisible();
});

// Arugula #2186: one Settings, You · Machine · Project · Team, and two
// ways to a machine's: its tab, and the machine's menu.
test("Settings' Machine tab sits beside You, Project and Team, at the first machine", async ({ page }) => {
  await open(page, "/settings", false);
  await expect(page.locator("[data-settings-scopes] [data-tab]")).toHaveText(["You", "Machine", "Project", "Team"]);
  await tab(page, "machine").click();
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(page.locator("h1")).toHaveText("Settings");
  await expect(tab(page, "machine")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('[data-settings-pick="machine"]')).toHaveValue(SUITE);
  await expect(row(page, "access")).toBeVisible();
  // And back to another scope, in the same tabs.
  await tab(page, "you").click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(tab(page, "you")).toHaveAttribute("aria-selected", "true");
});

test("the machine's menu's Settings… opens Settings at Machine, at the machine shown", async ({ page }) => {
  // Joined to a control, so the machine's name is a menu with one machine too (hostMenuShown).
  await page.route("**/api/host", async (r) => {
    const res = await r.fetch();
    await r.fulfill({ response: res, json: { ...(await res.json()), control: "https://control.arugula.io" } });
  });
  await open(page, `/p/${P}/machines/${SUITE}`, false);
  await page.locator(".host-button").first().click();
  await page.getByRole("menuitem", { name: "Settings…" }).click();
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(page.locator("h1")).toHaveText("Settings");
  await expect(tab(page, "machine")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("[data-machine-settings-page]")).toBeVisible();
  await expect(row(page, "access")).toBeVisible();
  // The page keeps reading /api/host: one still routed as the test ends isn't a failure.
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

test("a machine's old Settings addresses land on Settings' Machine", async ({ page }) => {
  // The old Machine settings page's address is Machine's in Settings' tabs; naming no machine, the first.
  await open(page, "/settings/machine", false);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(tab(page, "machine")).toHaveAttribute("aria-selected", "true");
  // Control's page sends `#settings=machine` here, over the machines (machine-paths' MOVES):
  // the list names no machine, so Machines opens at the first.
  await page.goto(`/p/${P}/machines#settings=machine`);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*$`));
  await expect(row(page, "access")).toBeVisible();
  // Back doesn't land on the old address again.
  await page.goBack();
  await expect(page).not.toHaveURL(/#settings/);
  await page.goto(`/p/${P}/machines#settings=remote-sessions`);
  await expect(page).toHaveURL(new RegExp(`/settings/machine/${SUITE}[^/]*/access$`));
  // Another of control's sections: You's; account is Sign-in and security now, Preferences its own.
  await page.goto(`/p/${P}/machines#settings=account`);
  await expect(page).toHaveURL(/\/settings\/you\/security$/);
  await page.goto(`/p/${P}/machines#settings=preferences`);
  await expect(page).toHaveURL(/\/settings\/you\/preferences$/);
  // On a machine's page, the old address lands on the machine shown, as its menu's Settings… does.
  await reset(page);
  const [pane] = await panes(page);
  await page.goto(`/p/${P}/machines?pane=${pane}#settings=machine`);
  await expect(page).toHaveURL(/\/settings\/machine\/[0-9a-f]+[^/]*$/);
  await expect(page.locator("[data-machine-settings-page]")).toBeVisible();
  await expect(tab(page, "machine")).toHaveAttribute("aria-selected", "true");
});
