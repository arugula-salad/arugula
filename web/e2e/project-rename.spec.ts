// Renaming from a project's Settings, General (Arugula #892, #2435): the
// new name is what the platform lists after the PATCH and after a reload,
// and a refused rename says why under its field, keeping what was typed.
// On the fixture page of move-to-project.spec.ts (the app's own platform
// pages), with the platform's answers this spec's: a list that keeps what
// each PATCH saved. The real platform's rename and reload is the cloud's
// rename spec.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const SPARE = "prj_aaaa0004";
/** Where `RENAME_SHOTS=dir` puts the refused rename's picture. */
const SHOTS = process.env.RENAME_SHOTS;
const DEFAULT = "prj_aaaa0002";

const team = { id: "tm_1", name: "cryptics", role: "owner", members: [] };
const owner = { kind: "team", id: "tm_1", name: "cryptics" };

interface Platform {
  names: Record<string, string>;
  patches: { id: string; body: unknown }[];
}

/** The fixture page at `path`, with a platform whose list keeps each saved
 * name; `refuse` answers a PATCH instead, as `{status, error}`. */
async function open(page: Page, path: string, refuse?: { status: number; error: string }): Promise<Platform> {
  const seen: Platform = { names: { [DEFAULT]: "cryptics", [SPARE]: "Spare" }, patches: [] };
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  const project = (id: string) => ({ id, name: seen.names[id], owner, team, slug: null, archived: false });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) =>
    json(r, { me: { account: "acct_a", login: "jake", name: "Jake" }, projects: [DEFAULT, SPARE].map(project), hosted: false }),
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

test("a refused rename says why under its field and keeps what was typed", async ({ page }) => {
  const seen = await open(page, `/p/${SPARE}/settings#general`, { status: 400, error: "a project's name is 1 to 128 characters, on one line" });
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

// Waiting on the pick for #2435's default project (A1, A2 or A3): a team's
// default project, listed under the team's name today, renamed from its
// General. A1: the list shows the project's own name after the reload, and
// the form says the team keeps its name. A2: the form renames the team. A3:
// the field is read only, with the way to the team's settings.
test.fixme("a team's default project renamed from Settings, General shows the name it was given after a reload", async ({ page }) => {
  await open(page, `/p/${DEFAULT}/settings#general`);
});
