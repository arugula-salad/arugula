// Renaming a project and a team (Arugula #892, #2435): a project renamed
// from its Settings, General is listed by its new name after a reload, a
// team's default project too, and the form says the team keeps its name,
// with the way to rename it. A team's owner renames it from the Team name
// section at the top of its settings, in the team's next version, which
// the page trims as control keeps a name. A refused rename, of either,
// says why under its field and keeps what was typed.
// On the fixture page of move-to-project.spec.ts (the app's own platform
// pages), with the platform's and the hub's answers this spec's: a list
// that keeps what each PATCH saved, and a team whose name is its latest
// version's. The real platform's and control's are the cloud's
// rename-platform.spec.ts.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const SPARE = "prj_aaaa0004";
const DEFAULT = "prj_aaaa0002";
const TEAM = "tm_1";
/** Where `RENAME_SHOTS=dir` puts the forms' pictures. */
const SHOTS = process.env.RENAME_SHOTS;

interface Refusal {
  status: number;
  error: string;
}

interface Hub {
  names: Record<string, string>;
  team: string;
  version: number;
  patches: { id: string; body: unknown }[];
  rosters: { name: string; version: number }[];
}

/** The fixture page at `path`, with a platform whose list keeps each saved
 * name, and a hub whose team is named by its latest version. `refuse`
 * answers a project's PATCH, `refuseTeam` a team's next version, instead. */
async function open(page: Page, path: string, { refuse, refuseTeam }: { refuse?: Refusal; refuseTeam?: Refusal } = {}): Promise<Hub> {
  const seen: Hub = { names: { [DEFAULT]: "cryptics", [SPARE]: "Spare" }, team: "cryptics", version: 3, patches: [], rosters: [] };
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  const me = { account: "acct_a", root: "-", role: "owner", name: "jake" };
  const team = () => ({ id: TEAM, name: seen.team, role: "owner", members: [{ account: me.account, name: "Jake", role: "owner" }] });
  const project = (id: string) => ({ id, name: seen.names[id], owner: { kind: "team", id: TEAM, name: seen.team }, team: team(), slug: null, archived: false });
  const roster = () => ({ v: 1, team: TEAM, name: seen.team, version: seen.version, at: 1, members: [me], by: "", sig: "" });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) =>
    json(r, { me: { account: me.account, login: "jake", name: "Jake" }, projects: [DEFAULT, SPARE].map(project), hosted: false }),
  );
  await page.route(/\/api\/projects\/prj_[0-9a-f]+$/, (r) => {
    const id = /\/api\/projects\/(prj_[0-9a-f]+)$/.exec(r.request().url())![1]!;
    if (r.request().method() !== "PATCH") return r.fallback();
    const body = r.request().postDataJSON() as { name?: string };
    seen.patches.push({ id, body });
    if (refuse) return json(r, { error: refuse.error }, refuse.status);
    if (body.name) seen.names[id] = body.name;
    return json(r, project(id));
  });
  await page.route(/\/api\/teams$/, (r) => json(r, { teams: [{ team: TEAM, pin: null, locked: false, roster: roster(), role: "owner", names: { [me.account]: "Jake" } }] }));
  await page.route(new RegExp(`/api/teams/${TEAM}/roster$`), (r) => {
    const { roster: next } = r.request().postDataJSON() as { roster: { name: string; version: number } };
    seen.rosters.push({ name: next.name, version: next.version });
    if (refuseTeam) return json(r, { error: refuseTeam.error }, refuseTeam.status);
    seen.team = next.name;
    seen.version = next.version;
    return json(r, {});
  });
  const body = await fixturePage("./move-to-project-page.tsx");
  // Every page load is the fixture's: settings' own addresses too, on a reload.
  await page.route(/.*/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
  return seen;
}

test.use({ viewport: { width: 1280, height: 900 } });

test("a project renamed from Settings, General keeps its new name after a reload", async ({ page }) => {
  const seen = await open(page, `/p/${SPARE}/settings#general`);
  const field = page.locator("[data-project-name]");
  await expect(field).toHaveValue("Spare");
  await field.fill("  Spares  ");
  await page.locator("[data-project-rename]").click();
  await expect.poll(() => seen.patches).toEqual([{ id: SPARE, body: { name: "Spares" } }]);
  await expect(field).toHaveValue("Spares");
  // Nothing to rename to now: the button waits for a change.
  await expect(page.locator("[data-project-rename]")).toBeDisabled();
  await expect(page.locator("[data-project-rename-error], [data-project-general-error]")).toHaveCount(0);

  await page.reload();
  await expect(page.locator("[data-project-name]")).toHaveValue("Spares");
});

test("a team's default project is renamed, not its team, and the form says so with the way to the team's name", async ({ page }) => {
  const seen = await open(page, `/p/${DEFAULT}/settings#general`);
  const note = page.locator("[data-project-rename-note]");
  await expect(note).toHaveText("Renames this project. The team cryptics keeps its name: rename it in the team's settings.");
  if (SHOTS) await page.locator("[data-project-general]").screenshot({ path: `${SHOTS}/project-general.png` });
  await page.locator("[data-project-name]").fill("cryptids");
  await page.locator("[data-project-rename]").click();
  await expect.poll(() => seen.patches).toEqual([{ id: DEFAULT, body: { name: "cryptids" } }]);
  await page.reload();
  await expect(page.locator("[data-project-name]")).toHaveValue("cryptids");
  // The team kept its name, and nothing was sent to it.
  await expect(note).toContainText("The team cryptics keeps its name");
  expect(seen.rosters).toEqual([]);

  await note.locator("[data-project-team-settings]").click();
  await expect(page).toHaveURL(new RegExp(`/settings/team/${TEAM}[^/]*/team-name$`));
  await expect(page.locator("[data-team-name]")).toHaveValue("cryptics");
});

test("a team's owner renames it from the top of its settings, trimmed, and it keeps the name after a reload", async ({ page }) => {
  const seen = await open(page, `/settings/team/${TEAM}/team-name`);
  const section = page.locator("[data-team-name-section]");
  await expect(section).toContainText("Renames the team for everyone in it. Its projects keep their names.");
  // At the top: before Members.
  await expect(page.locator("[data-owner-members]")).toHaveCount(1);
  const first = await page.evaluate(() => {
    const [name, members] = ["[data-team-name-section]", "[data-owner-members]"].map((q) => document.querySelector(q)!);
    return !!(name!.compareDocumentPosition(members!) & Node.DOCUMENT_POSITION_FOLLOWING);
  });
  expect(first).toBe(true);
  const field = page.locator("[data-team-name]");
  await expect(field).toHaveValue("cryptics");
  await expect(page.locator("[data-team-rename]")).toBeDisabled();
  if (SHOTS) await section.screenshot({ path: `${SHOTS}/team-name.png` });
  await field.fill("  cryptids  ");
  await page.locator("[data-team-rename]").click();
  await expect.poll(() => seen.rosters).toEqual([{ name: "cryptids", version: 4 }]);
  await expect(field).toHaveValue("cryptids");
  await expect(page.locator("[data-team-rename]")).toBeDisabled();
  await expect(page.locator("[data-team-name-error]")).toHaveCount(0);

  await page.reload();
  await expect(page.locator("[data-team-name]")).toHaveValue("cryptids");
  // Its projects kept theirs.
  expect(seen.names).toEqual({ [DEFAULT]: "cryptics", [SPARE]: "Spare" });
  expect(seen.patches).toEqual([]);
});

test("a refused team rename says why under its field and keeps what was typed", async ({ page }) => {
  const error = "the team changed while you were at it; try again";
  const seen = await open(page, `/settings/team/${TEAM}/team-name`, { refuseTeam: { status: 409, error } });
  const field = page.locator("[data-team-name]");
  await field.fill("cryptids");
  await page.locator("[data-team-rename]").click();
  await expect(page.locator("[data-team-name-error]")).toHaveText(error);
  await expect(page.locator("[data-team-name-error]")).toHaveAttribute("role", "alert");
  await expect(field).toHaveValue("cryptids");
  expect(seen.rosters).toHaveLength(1);
  await expect(page.locator("[data-team-rename]")).toBeEnabled();
});

test("a refused rename says why under its field and keeps what was typed", async ({ page }) => {
  const seen = await open(page, `/p/${SPARE}/settings#general`, { refuse: { status: 400, error: "a project's name is 1 to 128 characters, on one line" } });
  const field = page.locator("[data-project-name]");
  await field.fill("Spares");
  await page.locator("[data-project-rename]").click();
  if (SHOTS) {
    await expect(page.locator("[data-project-general] .control-error")).toBeVisible();
    await page.locator("[data-project-general]").screenshot({ path: `${SHOTS}/refused-rename.png` });
  }
  const said = page.locator("[data-project-rename-error]");
  await expect(said).toHaveText("a project's name is 1 to 128 characters, on one line");
  await expect(said).toHaveAttribute("role", "alert");
  // Under the Rename form, not at the section's foot with the rest.
  await expect(page.locator("form[aria-label='Rename'] + [data-project-rename-error]")).toHaveCount(1);
  await expect(page.locator("[data-project-general-error]")).toHaveCount(0);
  await expect(field).toHaveValue("Spares");
  expect(seen.patches).toHaveLength(1);
  await expect(page.locator("[data-project-rename]")).toBeEnabled();

  // A refusal that isn't the rename's stays at the section's foot.
  await page.locator("[data-project-archive]").click();
  await expect(page.locator("[data-project-general-error]")).toHaveText("a project's name is 1 to 128 characters, on one line");
  await expect(page.locator("[data-project-rename-error]")).toHaveCount(0);
});
