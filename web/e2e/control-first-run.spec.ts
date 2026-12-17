// Control's first page for a new account (Arugula #2335): Add a machine,
// with no "You aren't in a team" ahead of it. Being in no team is fine
// (teams are an extra); the word about a machine someone else's team has
// comes under the join command, where `arugulad join` would say so.
// Control isn't here: /control.json is made up on the suite's daemon, and
// its API is routed on the page, as control-redirect.spec.ts's is.
import { generateKeyPairSync } from "node:crypto";
import { expect, test, type Page } from "@playwright/test";

// Control's routes are on the page, and a service worker would take them.
test.use({ serviceWorkers: "block" });

const issuer = generateKeyPairSync("ed25519");
const jwks = { keys: [{ kty: "OKP", crv: "Ed25519", kid: "k1", alg: "EdDSA", use: "sig", x: issuer.publicKey.export({ format: "jwk" }).x }] };

/** Signed in to a control with no machines, and `teams` as its answer. */
async function asControl(page: Page, teams: unknown) {
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: new URL(r.request().url()).origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks }));
  await page.route(/\/api\//, (r) => {
    const path = new URL(r.request().url()).pathname;
    if (path === "/api/me") return r.fulfill({ json: { account: "a1", login: "newcomer", name: "Newcomer", root: null, passkeys: 0 } });
    if (path === "/api/directory") return r.fulfill({ json: { daemons: [] } });
    if (path === "/api/teams") return r.fulfill({ json: teams });
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
}

test("a new account's first page is Add a machine, and says no team is fine by saying nothing", async ({ page }) => {
  await asControl(page, { teams: [], asked: [] });
  await expect(page.locator("main h1")).toHaveText("Add a machine");
  await expect(page.locator("main")).not.toContainText("You aren't in a team");
  // The word about someone else's team, under the join command alone.
  const word = page.locator("[data-not-in-team]");
  await expect(word).toHaveCount(1);
  await expect(page.locator(".control-steps [data-not-in-team]")).toHaveText(/^Already in someone's team\? If arugulad join says the machine is in one/);
});

test("waiting on a team's owner still says so, first", async ({ page }) => {
  await asControl(page, { teams: [], asked: [{ team: "tm_9", name: "Pluto", owners: ["Sam"] }] });
  await expect(page.locator('[data-asked="tm_9"]')).toContainText("Waiting for Sam to add you to Pluto.");
  await expect(page.locator("main h1")).toHaveText("Add your own machine");
  await expect(page.locator("main")).not.toContainText("You aren't in a team");
});
