// Settings' Team scope (Arugula #1106, Lift 7 #1487): the owner's sections
// in one flat list (the team's own, then what every project starts with), a
// kit row each with what's set, opening in place at its address; with no
// section named, every row is closed. Members lists the roster; its owners
// invite people, change roles and remove them in place, on control's word,
// and making or removing an owner is a ↗ row to control's page (aru-141).
// Machines lists what control's directory says is the owner's, one of yours
// opening its settings, and changes them in place the same way. Chat is who
// in the team may @channel and set topics, its owners' to switch; whether
// you have chat is yours, in You's Preferences, on unless you turned it
// off (Arugula #2191). Labs is control's Teams panel's list of flags (Arugula #1118),
// only with `dev`. No other ↗ rows: a read that fails says so. On #971's
// fixture page (move-to-project-page.tsx): the platform's answers are this
// spec's.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const ME = "prj_aaaa0001";
const SITE = "prj_aaaa0002";
const SHOP = "prj_aaaa0003";

const roster = [
  { account: "acct_a", name: "Sam", role: "owner" },
  { account: "acct_b", name: "Jo", role: "editor" },
];
const projects = (role: string) => [
  { id: ME, name: "Default", owner: { kind: "personal" }, team: null },
  { id: SITE, name: "Site", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role, members: roster } },
  { id: SHOP, name: "Shop", owner: { kind: "team", id: "tm_2", name: "Bakery" }, team: { id: "tm_2", name: "Bakery", role: "viewer", members: roster } },
];

// Mine, a team's; Jo's, the same team's; mine, no team's; a Cloud workspace's box; Jo's, another team's.
const directory = [
  { id: "dmn_orchard", name: "orchard", urls: [], online: true, last_seen: Date.now(), team: "tm_1" },
  { id: "dmn_kiln", name: "kiln", urls: [], online: false, last_seen: Date.now() - 3 * 3600_000, team: "tm_1", account: "acct_b", owner_name: "Jo" },
  { id: "dmn_attic", name: "attic", urls: [], online: true, last_seen: Date.now(), team: null },
  { id: "dmn_box", name: "box", urls: [], online: true, last_seen: Date.now(), team: "tm_1", hosted: { cert: {} } },
  { id: "dmn_mill", name: "mill", urls: [], online: true, last_seen: Date.now(), team: "tm_2", account: "acct_b", owner_name: "Jo" },
];

const HUB = "https://control.test";

const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });

// `GET /api/flags`: yours, and each team's with whether you own it.
const kept = (dev = true) => ({
  account: { studio: true },
  teams: { tm_1: { flags: { "sandbox-providers": false }, owner: true }, tm_2: { flags: {}, owner: false } },
  dev,
});

/** The fixture page at `path`, with the platform's answers. `flags` is
 * `/api/flags`' answer, or null for a 404; `hub` adds the hub's answers
 * (else `/api/teams` is a 404). */
async function open(
  page: Page,
  path: string,
  { role = "owner", dir = true, flags = kept() as unknown, hub }: { role?: string; dir?: boolean; flags?: unknown; hub?: (page: Page) => Promise<void> } = {},
) {
  // What this spec doesn't answer, nobody does.
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  // Control's page, as the hub says (`x-arugula-hub`).
  await page.route(/\/api\/projects$/, (r) =>
    r.fulfill({ contentType: "application/json", headers: { "x-arugula-hub": HUB }, body: JSON.stringify({ me: { account: "acct_a", login: "sam", name: "Sam" }, projects: projects(role), hosted: false }) }),
  );
  await page.route(/\/api\/(projects|owners)\/[^/]+\/settings$/, (r) => json(r, []));
  // Settings › Machines lists the machines with grants: orchard, not attic.
  await page.route(/\/api\/grants$/, (r) => json(r, { grants: [{ id: "g1", live: true, power: "threads.read", subject: { kind: "daemon", id: "dmn_orchard", name: "orchard" }, scope: { kind: "account", id: "acct_a" } }] }));
  await page.route(/\/api\/flags$/, (r) => (flags === null ? r.fulfill({ status: 404, body: "" }) : json(r, flags)));
  await page.route(/\/api\/directory$/, (r) => (dir ? json(r, { daemons: directory, offers: [] }) : json(r, { error: "control is down" }, 500)));
  await hub?.(page);
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/(p\/prj_|settings|t\/)/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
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
const section = (page: Page, id: string) => page.locator(`[data-settings-section="${id}"]`);
/** Each row's title, in the list's order. */
const titles = (page: Page) => page.locator("[data-settings-row] > button [data-row-title]");

test.use({ viewport: { width: 1280, height: 900 } });

test("a team's owner: a flat list; the roster, saying so when the hub's teams fail, the team's machines, and its Labs flags", async ({ page }) => {
  await open(page, "/settings/team/tm_1");
  // Its sections in their order, in one list: Team name first, its owners' (Arugula #2435), Teams under Members (Arugula #2335), Project defaults before Labs. None open until one's asked for.
  await expect(titles(page)).toHaveText([/^Team name/, /^Members/, /^Teams/, /^Machines/, /^Chat/, /^Project defaults/, /^Labs/]);
  await expect(page.locator('[data-settings-row] > button[aria-expanded="true"]')).toHaveCount(0);
  await expect(section(page, "members")).toBeHidden();
  // Members: the roster, and why it can't be changed here: no ↗ to control's Teams.
  await line(page, "members").click();
  await expect(page).toHaveURL(/\/settings\/team\/tm_1[^/]*\/members$/);
  await expect(section(page, "members")).toBeVisible();
  await expect(section(page, "members").locator("[data-owner-member]")).toHaveText(["SamOwner", "JoEditor"]);
  await expect(section(page, "members")).toContainText("not here");
  await expect(section(page, "members").locator("[data-settings-control]")).toHaveCount(0);
  // Machines: the team's computers, not the Cloud workspace's box, not another team's.
  await expect(row(page, "machines")).toHaveAttribute("data-settings-summary", "2 machines · 1 online");
  await pick(page, "machines");
  await expect(page).toHaveURL(/\/settings\/team\/tm_1[^/]*\/machines$/);
  const machines = section(page, "machines");
  await expect(machines).toBeVisible();
  await expect(section(page, "members")).toBeHidden();
  await expect(machines.locator("[data-owner-machine]")).toHaveCount(2);
  await expect(machines.locator('[data-owner-machine="dmn_kiln"]')).toContainText("Jo's");
  await expect(machines.locator('[data-owner-machine="dmn_kiln"]')).toContainText("Offline, seen 3h ago");
  // No ↗ to control's page while the hub's teams aren't read; the join command.
  await expect(machines.locator("[data-settings-control]")).toHaveCount(0);
  await expect(machines.locator("[data-join-cmd]")).toHaveText(`arugulad join ${HUB} --team tm_1`);
  // Mine opens its settings.
  await machines.locator('[data-owner-machine-open="dmn_orchard"]').click();
  await expect(page).toHaveURL(/\/settings\/machine\/dmn_orchard/);
  // Labs: the team's flags, which its owner sets here.
  await page.goto("/settings/team/tm_1/labs");
  const labs = section(page, "labs");
  await expect(row(page, "labs")).toHaveAttribute("data-settings-summary", "1 set");
  await expect(labs.locator('[data-labs-flag="sandbox-providers"] select')).toHaveValue("off");
  await expect(labs.locator('[data-labs-flag="agent-delegation"]')).toHaveCount(0);
  await expect(labs.locator('[data-labs-flag="call-transcriber"]')).toHaveCount(0);
  const sent: unknown[] = [];
  await page.route(/\/api\/flags$/, (r) =>
    r.request().method() === "POST"
      ? (sent.push(r.request().postDataJSON()), r.fulfill({ contentType: "application/json", body: JSON.stringify({ flags: { "sandbox-providers": false, studio: true } }) }))
      : r.fallback(),
  );
  await labs.locator('[data-labs-flag="studio"] select').selectOption("on");
  await expect(row(page, "labs")).toHaveAttribute("data-settings-summary", "2 set");
  expect(sent).toEqual([{ name: "studio", on: true, team: "tm_1" }]);
});

test("Labs: yours to set on Just you, a team's to read for its viewers, and none without Developer settings", async ({ page }) => {
  await open(page, "/settings/team/personal/labs");
  await expect(section(page, "labs").locator('[data-labs-flag="studio"] select')).toHaveValue("on");
  await page.goto("/settings/team/tm_2/labs");
  const theirs = section(page, "labs");
  await expect(theirs).toContainText("Bakery's owners set its own");
  await expect(theirs.locator("[data-labs-flag] select")).toHaveCount(0);
  await expect(theirs.locator('[data-labs-flag="studio"]')).toContainText("Not set");
  // Strangers never see Labs.
  await open(page, "/settings/team/tm_1", { flags: kept(false) });
  await expect(titles(page)).toHaveText([/^Team name/, /^Members/, /^Teams/, /^Machines/, /^Chat/, /^Project defaults/]);
});

test("Labs whose flags don't load says so, with no ↗ to control's page", async ({ page }) => {
  await open(page, "/settings/team/tm_1/labs", { flags: null });
  await expect(row(page, "labs")).toHaveAttribute("data-settings-summary", "Couldn't load");
  await expect(section(page, "labs")).toBeVisible();
  await expect(section(page, "labs")).toContainText("Request failed (404)");
  await expect(section(page, "labs").locator("[data-settings-control]")).toHaveCount(0);
});

// Arugula #1707: a blip that fails every read at once leaves Machines,
// Chat, Project defaults and Labs saying why, each with Try again, which
// loads it in place once the answers are back.
test("a team's rows whose reads fail say why and load again on Try again", async ({ page }) => {
  let down = true;
  await open(page, "/settings/team/tm_1/machines");
  // Registered after `open`'s, so these answer first: down, then back.
  await page.route(/\/api\/flags$/, (r) => (down ? json(r, { error: "control is restarting" }, 502) : json(r, kept())));
  await page.route(/\/api\/directory$/, (r) => (down ? json(r, { error: "control is restarting" }, 502) : json(r, { daemons: directory, offers: [] })));
  await page.route(/\/api\/owners\/[^/]+\/settings$/, (r) => (down ? json(r, { error: "control is restarting" }, 502) : json(r, [])));
  await page.route(/\/api\/chat\/teams\/[^/]+\/settings$/, (r) =>
    down ? json(r, { error: "control is restarting" }, 502) : json(r, { broadcast_owners: false, topic_owners: false }),
  );
  for (const id of ["machines", "team-chat", "defaults", "labs"]) {
    down = true;
    await page.goto(`/settings/team/tm_1/${id}`);
    for (const each of ["machines", "team-chat", "defaults", "labs"]) await expect(row(page, each)).toHaveAttribute("data-settings-summary", "Couldn't load");
    const s = section(page, id);
    await expect(s.locator("[data-load-failed]")).toContainText("control is restarting");
    down = false;
    await s.locator("[data-load-retry]").click();
    await expect(s.locator("[data-load-failed]")).toHaveCount(0);
    await expect(row(page, id)).not.toHaveAttribute("data-settings-summary", "Couldn't load");
  }
});

test("Chat: a team's owner says who may @channel and set topics; a viewer reads it, and no team switches chat itself (Arugula #2191)", async ({ page }) => {
  const sent: unknown[] = [];
  await open(page, "/settings/team/tm_1/team-chat", {
    hub: (p) =>
      p.route(/\/api\/chat\/teams\/[^/]+\/settings$/, (r) => {
        if (r.request().method() !== "PUT") return json(r, { broadcast_owners: false, topic_owners: false });
        const put = r.request().postDataJSON();
        sent.push(put);
        return json(r, put);
      }),
  });
  const chat = section(page, "team-chat");
  await expect(row(page, "team-chat")).toHaveAttribute("data-settings-summary", "Everyone may @channel and set topics");
  await expect(chat.getByRole("switch")).toHaveCount(2);
  await expect(chat.locator("[data-team-chat-on]")).toHaveCount(0);
  const broadcast = chat.locator('[data-chat-owners-only="tm_1"]');
  await expect(broadcast).toBeEnabled();
  await broadcast.click();
  await expect(broadcast).toBeChecked();
  await expect(row(page, "team-chat")).toHaveAttribute("data-settings-summary", "Owners only: @channel");
  expect(sent).toEqual([{ broadcast_owners: true, topic_owners: false }]);
  // Bakery's viewer: the same switches, read-only.
  await page.goto("/settings/team/tm_2/team-chat");
  await expect(section(page, "team-chat").locator('[data-chat-owners-only="tm_2"]')).toBeDisabled();
  await expect(section(page, "team-chat")).toContainText("Its owners change these.");
});

test("Chat: yours is on until you turn it off, in You's Preferences, and on again unsets it (Arugula #2191)", async ({ page }) => {
  const sent: unknown[] = [];
  let account: Record<string, boolean> = { studio: true };
  await open(page, "/settings/you/preferences", {
    hub: (p) =>
      p.route(/\/api\/flags$/, (r) => {
        if (r.request().method() !== "POST") return json(r, { ...kept(), account });
        const b = r.request().postDataJSON() as { name: string; on: boolean | null };
        sent.push(b);
        account = { studio: true, ...(b.on === null ? {} : { [b.name]: b.on }) };
        return json(r, { flags: account });
      }),
  });
  const mine = section(page, "preferences").getByRole("switch", { name: "Chat", exact: true });
  // Never set: on, though no team of yours turned it on.
  await expect(mine).toBeChecked();
  await mine.click();
  await expect(mine).not.toBeChecked();
  await page.reload();
  await expect(mine).not.toBeChecked();
  await mine.click();
  await expect(mine).toBeChecked();
  expect(sent).toEqual([
    { name: "chat", on: false },
    { name: "chat", on: null },
  ]);
});

test("Calls: a team's owner turns calls and transcription on and off and keeps transcripts N days, 90 unless they change it; nobody else sees it (Arugula #1924, #2344)", async ({ page }) => {
  const calls = [
    { key: "call_stt", value: "local", source: "default" },
    { key: "call_transcript_days", value: 90, source: "default" },
    { key: "call_transcription", value: true, source: "default" },
    { key: "calls", value: true, source: "default" },
  ];
  const sent: unknown[] = [];
  await open(page, "/settings/team/tm_1/calls", {
    hub: (p) =>
      p.route(/\/api\/owners\/tm_1\/settings$/, (r) => {
        if (r.request().method() !== "PUT") return json(r, calls);
        const put = r.request().postDataJSON() as { key: string; value: unknown };
        sent.push(put);
        return json(r, { key: put.key, value: put.value, source: put.value === null ? "default" : "owner" });
      }),
  });
  const s = section(page, "calls");
  await expect(row(page, "calls")).toHaveAttribute("data-settings-summary", "On · Transcribed · Kept 90 days");
  await expect(s.locator('[data-calls-keep="tm_1"]')).toHaveValue("90");
  await expect(s.locator('[data-calls-keep-note="tm_1"]')).toHaveText("90 days unless you change it.");
  const stt = s.locator('[data-calls-stt="tm_1"]');
  await expect(stt).toHaveValue("local");
  await expect(stt.locator('option[value="cloud"]')).toHaveJSProperty("disabled", true);

  await s.locator('[data-calls-keep="tm_1"]').selectOption("30");
  await expect(row(page, "calls")).toHaveAttribute("data-settings-summary", "On · Transcribed · Kept 30 days");
  await expect(s.locator('[data-calls-keep-note="tm_1"]')).toHaveCount(0);
  await s.locator('[data-calls-transcription="tm_1"]').click();
  await expect(row(page, "calls")).toHaveAttribute("data-settings-summary", "On · Not transcribed");
  await expect(stt).toHaveCount(0);
  await expect(s.locator('[data-calls-keep="tm_1"]')).toBeVisible();
  await s.locator('[data-calls-on="tm_1"]').click();
  await expect(row(page, "calls")).toHaveAttribute("data-settings-summary", "Off");
  await expect(s.locator('[data-calls-transcription="tm_1"]')).toHaveCount(0);
  await s.locator('[data-calls-on="tm_1"]').click();
  await expect(s.locator('[data-calls-on="tm_1"]')).toBeChecked();
  expect(sent).toEqual([
    { key: "call_transcript_days", value: 30 },
    { key: "call_transcription", value: false },
    { key: "calls", value: false },
    { key: "calls", value: null },
  ]);

  // Bakery's viewer, and a server without the keys: no Calls row.
  await page.goto("/settings/team/tm_2");
  await expect(row(page, "members")).toBeVisible();
  await expect(row(page, "calls")).toHaveCount(0);
  await page.goto("/settings/team/personal");
  await expect(row(page, "machines")).toBeVisible();
  await expect(row(page, "calls")).toHaveCount(0);
});

test("Just you: your machines in no team, and no roster", async ({ page }) => {
  await open(page, "/settings/team/personal");
  await expect(row(page, "members")).toHaveCount(0);
  // Teams leads, where you'd look for New team… (Arugula #2335).
  await expect(page.locator("[data-settings-row]").first()).toHaveAttribute("data-settings-row", "teams");
  await expect(row(page, "machines")).toHaveAttribute("data-settings-summary", "1 machine · online");
  // No team is the normal case for Personal: every row it has loads (#1707).
  await expect(row(page, "defaults")).toHaveAttribute("data-settings-summary", /^Default project/);
  await expect(row(page, "labs")).toHaveAttribute("data-settings-summary", /set$/);
  await expect(page.locator("[data-load-failed]")).toHaveCount(0);
  await line(page, "machines").click();
  await expect(page).toHaveURL(/\/settings\/team\/personal\/machines$/);
  const machines = section(page, "machines");
  await expect(machines).toBeVisible();
  // attic has no grants yet, so it opens its own page, not Machines.
  await expect(machines.locator('[data-owner-machine-open="dmn_attic"]')).toHaveAttribute("href", /dmn_attic/);
  await expect(machines.locator('[data-owner-machine-open="dmn_attic"]')).not.toHaveAttribute("href", /\/settings\/machine\//);
  await expect(machines.locator("[data-settings-control]")).toHaveCount(0);
});

test("Just you in no team: Teams says a machine's team isn't your account's, and whom you wait on (#1825)", async ({ page }) => {
  await open(page, "/settings/team/personal", {
    hub: (p) => p.route(/\/api\/teams$/, (r) => json(r, { teams: [], asked: [{ team: "tm_9", name: "Pluto", owners: ["Sam"] }] })),
  });
  await expect(row(page, "teams")).toHaveAttribute("data-settings-summary", "1 waiting");
  await line(page, "teams").click();
  const teams = section(page, "teams");
  await expect(teams.locator('[data-teams-asked="tm_9"]')).toHaveText("Waiting for Sam to add you to Pluto.");
  await expect(teams).toContainText("that team has the machine, not your account: ask one of its owners for an invite link");
});

test("An invite to you by login or email: Teams lists it, Decline drops it and Join opens the team (Arugula #1830)", async ({ page }) => {
  const sent: string[] = [];
  const invited = [
    { id: "inv_pluto", team: "tm_9", name: "Pluto", role: "editor", by_name: "Sam", expires: Date.now() + 6 * 86_400_000 + 3600_000 },
    { id: "inv_moon", team: "tm_8", name: "Moon", role: "viewer", by_name: "", expires: Date.now() + 5 * 3600_000 },
  ];
  await open(page, "/settings/team/personal", {
    hub: async (p) => {
      await p.route(/\/api\/teams$/, (r) => json(r, { teams: [], asked: [], invited: invited.filter((i) => !sent.some((s) => s.includes(i.id))) }));
      await p.route(/\/api\/me\/team-invites\//, (r) => {
        sent.push(new URL(r.request().url()).pathname);
        return json(r, r.request().url().endsWith("/accept") ? { team: "tm_9", joined: true } : {});
      });
    },
  });
  await expect(row(page, "teams")).toHaveAttribute("data-settings-summary", "2 invites");
  await line(page, "teams").click();
  const teams = section(page, "teams");
  await expect(teams.locator('[data-team-invite="inv_pluto"]')).toContainText("Sam invited you to Pluto as an editor");
  await expect(teams.locator('[data-team-invite="inv_pluto"]')).toContainText("expires in 6 days");
  await expect(teams.locator('[data-team-invite="inv_moon"]')).toContainText("An owner invited you to Moon as a viewer");
  await expect(teams.locator('[data-team-invite="inv_moon"]')).toContainText("expires in 5 h");

  await teams.locator('[data-team-invite-decline="inv_moon"]').click();
  await expect.poll(() => sent).toEqual(["/api/me/team-invites/inv_moon/decline"]);
  await expect(teams.locator('[data-team-invite="inv_moon"]')).toHaveCount(0);

  await teams.locator('[data-team-invite-join="inv_pluto"]').click();
  await expect.poll(() => sent.at(-1)).toBe("/api/me/team-invites/inv_pluto/accept");
  await expect(page).toHaveURL(/\/settings\/team\/tm_9/);
});

test("a team's owner invites a person by login or email, sees who's invited, and revokes one (Arugula #1830)", async ({ page }) => {
  const sent: { method: string; path: string; body: unknown }[] = [];
  let pending = [{ id: "inv_dee", role: "viewer", to: "dee@example.com", to_name: "", email: true, by: "acct_a", by_name: "Sam", created: 1, expires: Date.now() + 7 * 86_400_000 }];
  const hub = async (p: Page) => {
    await p.route(/\/api\/teams(\/|$)/, async (r) => {
      const path = new URL(r.request().url()).pathname;
      const method = r.request().method();
      if (method === "GET" && path === "/api/teams") return json(r, { teams: [acme()] });
      if (method === "GET" && path === "/api/teams/tm_1/presigned") return json(r, { invites: [] });
      if (method === "GET" && path === "/api/teams/tm_1/person-invites") return json(r, { invites: pending });
      sent.push({ method, path, body: method === "POST" ? r.request().postDataJSON() : null });
      if (method === "POST" && path === "/api/teams/tm_1/person-invites") {
        const made = { id: "inv_cy", role: "editor", to: "cy", to_name: "Cy Young", email: false, by: "acct_a", by_name: "Sam", created: 2, expires: Date.now() + 7 * 86_400_000 };
        pending = [...pending, made];
        return json(r, { invite: made });
      }
      if (method === "DELETE") pending = pending.filter((i) => !path.endsWith(i.id));
      return json(r, {});
    });
  };
  await open(page, "/settings/team/tm_1/members", { hub });
  const members = section(page, "members");
  await expect(members.locator('[data-person-invite="inv_dee"]')).toContainText("dee@example.com as a viewer, when they sign up with that address");

  await expect(members.locator("[data-invite-person-send]")).toBeDisabled();
  await members.locator("[data-invite-person-to]").fill(" cy ");
  await members.locator("[data-invite-person-send]").click();
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toMatchObject({ method: "POST", path: "/api/teams/tm_1/person-invites", body: { to: "cy", role: "editor" } });
  await expect(members.locator("[data-invite-person-sent]")).toContainText("Invited cy.");
  await expect(members.locator("[data-invite-person-to]")).toHaveValue("");
  await expect(members.locator('[data-person-invite="inv_cy"]')).toContainText("Cy Young (cy) as an editor");

  await members.locator('[data-revoke-person-invite="inv_dee"]').click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toMatchObject({ method: "DELETE", path: "/api/teams/tm_1/person-invites/inv_dee" });
  await expect(members.locator('[data-person-invite="inv_dee"]')).toHaveCount(0);
});

test("Teams is on every team's page, with New team…: a second team opens its settings (Arugula #1709)", async ({ page }) => {
  const made: unknown[] = [];
  await open(page, "/settings/team/tm_1", {
    hub: (p) =>
      p.route(/\/api\/teams$/, (r) => {
        if (r.request().method() !== "POST") return json(r, { teams: [acme()], asked: [] });
        made.push(r.request().postDataJSON());
        // The platform lists the new team with its default project, made as it's read.
        void p.route(/\/api\/projects$/, (q) =>
          json(q, {
            me: { account: "acct_a", login: "sam", name: "Sam" },
            projects: [...projects("owner"), { id: "prj_aaaa0009", name: "Crew", owner: { kind: "team", id: "tm_new", name: "Crew" }, team: { id: "tm_new", name: "Crew", role: "owner", members: [roster[0]] } }],
            hosted: false,
          }),
        );
        return json(r, { team: "tm_new" });
      }),
  });
  await expect(row(page, "teams")).toHaveAttribute("data-settings-summary", "1 team");
  await line(page, "teams").click();
  const teams = section(page, "teams");
  await expect(teams).not.toContainText("arugulad join");
  await teams.locator("[data-teams-new]").click();
  const dialog = page.locator("[data-new-team]");
  await expect(dialog.locator("[data-new-team-make]")).toBeDisabled();
  await expect(dialog.locator("[data-new-team-move]")).toHaveCount(0);
  await dialog.locator("[data-new-team-name]").fill("Crew");
  await dialog.locator("[data-new-team-make]").click();
  await expect(page).toHaveURL(/\/settings\/team\/tm_new/);
  expect(made).toEqual([{ name: "Crew" }]);
  await expect(dialog).toHaveCount(0);
  await expect(row(page, "members")).toBeVisible();
});

test("New team… on a hub that doesn't take it from the app opens control's Teams", async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { opened: string[] }).opened = [];
    window.open = (url?: string | URL) => ((window as unknown as { opened: string[] }).opened.push(String(url)), null);
  });
  await open(page, "/settings/team/personal/teams");
  await section(page, "teams").locator("[data-teams-new]").click();
  await page.locator("[data-new-team-name]").fill("Crew");
  await page.locator("[data-new-team-make]").click();
  await expect(page.locator("[data-new-team]")).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { opened: string[] }).opened)).toEqual([`${HUB}/#teams`]);
});

test("a team's viewer reads the roster without the ↗; a directory that fails says so in its row", async ({ page }) => {
  await open(page, "/settings/team/tm_2/members", { dir: false });
  const members = section(page, "members");
  await expect(members).toBeVisible();
  await expect(members.locator("[data-settings-control]")).toHaveCount(0);
  await expect(members).toContainText("Its owners invite people and change roles");
  await expect(row(page, "machines")).toHaveAttribute("data-settings-summary", "Couldn't load");
});

/** Acme as the hub has it: Sam owns it, Jo drives, Ann watches, and Dee
 * waits on an Ask me first link. */
const acme = (version = 4) => ({
  team: "tm_1",
  pin: { team: "tm_1", founder: "acct_a", founder_root: "-" },
  locked: false,
  role: "owner",
  roster: {
    v: 1,
    team: "tm_1",
    name: "Acme",
    version,
    at: 1,
    members: [
      { account: "acct_a", root: "-", role: "owner", name: "Sam" },
      { account: "acct_b", root: "-", role: "editor", name: "Jo" },
      { account: "acct_c", root: "-", role: "viewer", name: "Ann" },
    ],
    by: "",
    sig: "",
  },
  requests: [{ account: "acct_d", root: "r_d", name: "Dee Doe", created: 1, invite: { team: "tm_1", role: "viewer", made: 1, expires: Date.now() + 3600_000, key: "k_ask", by: "", sig: "" } }],
  names: { acct_a: "Sam", acct_b: "Jo", acct_c: "Ann" },
});

test("a team's owner changes the roster in place, on control's word; owners stay control's page's", async ({ page }) => {
  const sent: { method: string; path: string; body: unknown }[] = [];
  const hub = async (p: Page) => {
    await p.route(/\/api\/teams(\/|$)/, async (r) => {
      const path = new URL(r.request().url()).pathname;
      const method = r.request().method();
      if (method === "GET" && path === "/api/teams") return json(r, { teams: [acme()] });
      if (method === "GET" && path === "/api/teams/tm_1/presigned")
        return json(r, { invites: [{ key: "k_one", role: "viewer", expires: Date.now() + 3 * 3600_000, by: "acct_b", by_name: "Jo" }] });
      if (method === "GET" && path === "/api/teams/tm_1/person-invites") return json(r, { invites: [] });
      sent.push({ method, path, body: r.request().postDataJSON() });
      return json(r, {});
    });
  };
  await open(page, "/settings/team/tm_1/members", { hub });
  const members = section(page, "members");
  // Sam (you) and owners: a chip. The rest: a role and Remove.
  await expect(members.locator('[data-owner-member="acct_a"]')).toContainText("Sam (you)");
  await expect(members.locator('[data-owner-member="acct_a"] select')).toHaveCount(0);
  await expect(members.locator('[data-member-role="acct_b"]')).toHaveValue("editor");
  await expect(members.locator('[data-member-role="acct_c"]')).toHaveValue("viewer");
  await expect(members.locator('[data-member-role="acct_b"] option')).toHaveText(["Editor", "Viewer"]);
  await expect(members.locator('[data-settings-control="members"]')).toHaveCount(0);
  await expect(members.locator('[data-settings-control="owners"]')).toHaveAttribute("href", `${HUB}/#teams`);

  // A role: the next version, unsigned.
  await members.locator('[data-member-role="acct_c"]').selectOption("editor");
  await expect.poll(() => sent.length).toBe(1);
  const roster = (n: number) => (sent[n].body as { roster: { version: number; by: string; sig: string; members: { account: string; role: string; name: string; root: string }[] } }).roster;
  expect(sent[0].path).toBe("/api/teams/tm_1/roster");
  expect(roster(0)).toMatchObject({ version: 5, by: "", sig: "" });
  expect(roster(0).members.find((m) => m.account === "acct_c")?.role).toBe("editor");

  // Remove asks first.
  await members.locator('[data-remove-member="acct_b"]').click();
  await expect(page.locator("[data-confirm-dialog]")).toContainText("Remove Jo from Acme?");
  await page.locator("[data-confirm-remove]").click();
  await expect.poll(() => sent.length).toBe(2);
  expect(roster(1).members.map((m) => m.account)).toEqual(["acct_a", "acct_c"]);

  // Who waits: let in with the link's role and their root, or turned down.
  await members.locator('[data-admit="acct_d"]').click();
  await expect.poll(() => sent.length).toBe(3);
  expect(roster(2).members.at(-1)).toEqual({ account: "acct_d", root: "r_d", role: "viewer", name: "Dee-Doe" });
  await members.locator('[data-reject="acct_d"]').click();
  await expect.poll(() => sent.length).toBe(4);
  expect(sent[3].path).toBe("/api/teams/tm_1/requests/acct_d/reject");

  // An invite link: control's word, opening on control's page.
  await members.locator("[data-invite-role]").selectOption("viewer");
  await members.locator("[data-invite-make]").click();
  await expect(members.locator("[data-invite-link]")).toHaveText(/^https:\/\/control\.test\/#pinvite=tm_1\.[0-9a-f]{64}$/);
  expect(sent[4]).toMatchObject({ path: "/api/teams/tm_1/invites", body: { role: "viewer", presigned: { team: "tm_1", role: "viewer", by: "", sig: "" } } });
  // Ask me first: the other kind of link.
  await members.locator("[data-invite-ask-first]").check();
  await members.locator("[data-invite-make]").click();
  await expect(members.locator("[data-invite-link]")).toHaveText(/^https:\/\/control\.test\/#askinvite=tm_1\.[0-9a-f]{64}$/);
  expect(sent[5]).toMatchObject({ path: "/api/teams/tm_1/invites", body: { role: "viewer", ask: { team: "tm_1", by: "", sig: "" } } });

  // One-click links nobody used yet, each revoked.
  await expect(members.locator('[data-presigned="k_one"]')).toContainText("For Viewer, from Jo");
  await members.locator('[data-cancel-presigned="k_one"]').click();
  await expect.poll(() => sent.length).toBe(7);
  expect(sent[6]).toMatchObject({ method: "DELETE", path: "/api/teams/tm_1/presigned/k_one" });
});

/** The hub's answers for Machines: Acme (Sam owns it) and Bakery (Sam
 * watches), every change kept in `sent`, and a move of `refuse` answered
 * with control's 409. */
function machinesHub(sent: { method: string; path: string; body: unknown }[], refuse = "") {
  return async (p: Page) => {
    await p.route(/\/api\/teams$/, (r) =>
      json(r, { teams: [acme(), { ...acme(), team: "tm_2", role: "viewer", pin: { team: "tm_2", founder: "acct_b", founder_root: "-" }, roster: { ...acme().roster, team: "tm_2", name: "Bakery" }, requests: [] }] }),
    );
    await p.route(/\/api\/teams\/tm_1\/presigned$/, (r) => json(r, { invites: [] }));
    await p.route(/\/api\/daemons\//, (r) => {
      const path = new URL(r.request().url()).pathname;
      sent.push({ method: r.request().method(), path, body: r.request().postDataJSON() });
      if (refuse && path === `/api/daemons/${refuse}/team`) return json(r, { error: "attic's Arugula is from before control's moves: update it first" }, 409);
      return json(r, {});
    });
  };
}

test("a team's Machines in place: Settings, Take out and Remove, bringing in one of yours, and Add a machine", async ({ page }) => {
  const sent: { method: string; path: string; body: unknown }[] = [];
  await open(page, "/settings/team/tm_1/machines", { hub: machinesHub(sent, "dmn_attic") });
  const machines = section(page, "machines");
  await expect(machines.locator('[data-take-out="dmn_orchard"]')).toHaveText("Take out of team");
  await expect(machines.locator('[data-owner-machine-open="dmn_orchard"]')).toHaveText("Settings");
  await expect(machines.locator('[data-owner-machine-open="dmn_orchard"]')).toHaveAttribute("href", /\/settings\/machine\/dmn_orchard/);
  // Jo's: the team's owner takes it out, never removes it.
  await expect(machines.locator('[data-remove-machine="dmn_kiln"]')).toHaveCount(0);
  await expect(machines.locator("[data-settings-control]")).toHaveCount(0);
  // The join command, for the team, on control's page.
  await expect(machines.locator("[data-join-cmd]")).toHaveText(`arugulad join ${HUB} --team tm_1`);

  // Take Jo's out: asked first, then a move to no team, unsigned.
  await machines.locator('[data-take-out="dmn_kiln"]').click();
  await expect(page.locator("[data-confirm-dialog]")).toContainText("Take kiln out of Acme?");
  await page.locator("[data-confirm-remove]").click();
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toMatchObject({ method: "POST", path: "/api/daemons/dmn_kiln/team", body: { team: null, by: "", sig: "" } });

  // Remove mine: asked first.
  await machines.locator('[data-remove-machine="dmn_orchard"]').click();
  await expect(page.locator("[data-confirm-dialog]")).toContainText("Remove orchard?");
  await page.locator("[data-confirm-remove]").click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toMatchObject({ method: "DELETE", path: "/api/daemons/dmn_orchard" });

  // Bring in attic, which is mine and in no team: a machine from before
  // control's moves says so.
  await machines.locator("[data-bring-in-pick]").selectOption("dmn_attic");
  await machines.locator("[data-bring-in-go]").click();
  await expect.poll(() => sent.length).toBe(3);
  expect(sent[2]).toMatchObject({ path: "/api/daemons/dmn_attic/team", body: { team: { team: "tm_1", founder: "acct_a", founder_root: "-" }, by: "", sig: "" } });
  await expect(machines).toContainText("attic's Arugula is from before control's moves: update it first");
});

test("Just you's Machines in place: move one into a team you may add to, and the join command", async ({ page }) => {
  const sent: { method: string; path: string; body: unknown }[] = [];
  await open(page, "/settings/team/personal/machines", { hub: machinesHub(sent) });
  const machines = section(page, "machines");
  // Acme, which Sam owns; not Bakery, which Sam only watches.
  await expect(machines.locator('[data-move-into="dmn_attic"] option')).toHaveText(["Move into a team…", "Acme"]);
  await expect(machines.locator("[data-join-cmd]")).toHaveText(`arugulad join ${HUB}`);
  await machines.locator('[data-move-into="dmn_attic"]').selectOption("tm_1");
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toMatchObject({ path: "/api/daemons/dmn_attic/team", body: { team: { team: "tm_1" }, by: "", sig: "" } });
});

// Allow shared characters (Arugula #1915, aru-145): a row of Project
// defaults, allowed unless a team's owners say not. A project can only
// disallow them, and only the owners change it: an editor reads it.
test("Allow shared characters: a team's owners disallow them for the team or one project; an editor reads it", async ({ page }) => {
  const sent: { path: string; body: unknown }[] = [];
  const answers = async (p: Page) => {
    await p.route(/\/api\/(projects|owners)\/[^/]+\/settings$/, (r) => {
      if (r.request().method() === "PUT") {
        sent.push({ path: new URL(r.request().url()).pathname, body: r.request().postDataJSON() });
        return json(r, {});
      }
      return json(r, [{ key: "shared_characters", value: true, source: "default" }]);
    });
  };
  await open(page, "/settings/team/tm_1/defaults", { hub: answers });
  const keyRow = section(page, "defaults").locator('[data-defaults-key="shared_characters"]');
  await expect(keyRow.locator("th")).toHaveText("Allow shared characters");
  const team = keyRow.locator('[data-defaults-cell="owner"] select');
  await expect(team.locator("option")).toHaveText(["Built-in (Allowed)", "Allowed", "Not allowed"]);
  // A project only disallows them.
  const site = keyRow.locator(`[data-defaults-cell="${SITE}"] select`);
  await expect(site.locator("option")).toHaveText(["Default (Allowed)", "Not allowed"]);
  await site.selectOption({ label: "Not allowed" });
  await team.selectOption({ label: "Not allowed" });
  await expect(site.locator("option").first()).toHaveText("Default (Not allowed)");
  await page.locator("[data-defaults-save]").click();
  await expect(page.locator("[data-defaults-bar]")).toHaveCount(0);
  expect(sent).toEqual([
    { path: "/api/owners/tm_1/settings", body: { key: "shared_characters", value: false } },
    { path: `/api/projects/${SITE}/settings`, body: { key: "shared_characters", value: false } },
  ]);

  // An editor changes the other rows, and reads this one.
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await open(page, "/settings/team/tm_1/defaults", { role: "editor", hub: answers });
  await expect(keyRow.locator('[data-defaults-cell="owner"] select')).toHaveCount(0);
  await expect(keyRow.locator('[data-defaults-cell="owner"]')).toHaveText("Allowed");
  await expect(keyRow.locator(`[data-defaults-cell="${SITE}"]`)).toHaveText("Default (Allowed)");
  await expect(section(page, "defaults").locator('[data-defaults-key="stall_minutes"] [data-defaults-cell="owner"] select')).toHaveCount(1);
  await expect(section(page, "defaults")).toContainText("Only Acme's owners change Allow shared characters.");
});
