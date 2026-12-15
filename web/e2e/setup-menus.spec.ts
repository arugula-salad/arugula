// #171, #180: a machine set up for nothing optional (no --block-listen, no
// sandbox provider, no studio) offers nothing that would fail for setup nobody
// mentioned. VM, sandbox and studio items aren't in its menus; Open a
// port… and Open in editor say how to turn block sites on, with a link,
// instead of failing.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { menuItem, menuItems, paneEl, panes, reset } from "./helpers";
import { ANY, daemonPort } from "./ports";
import { labs } from "./labs";

let APP = "";
test.use({ baseURL: async ({}, use) => use(APP) });
test.describe.configure({ mode: "serial" });

let state = "";
let daemon: ChildProcess | undefined;

test.beforeAll(async () => {
  state = mkdtempSync(join(tmpdir(), "ilg-e2e-setup-menus-"));
  daemon = spawn("../target/debug/arugulad", ["--listen", ANY, "--shell", "bash --norc --noprofile"], {
    stdio: "ignore",
    env: {
      ...process.env,
      ARUGULA_STATE_DIR: labs(state),
    },
  });
  APP = `http://127.0.0.1:${await daemonPort(state, daemon)}`;
});

test.afterAll(async () => {
  daemon?.kill("SIGKILL");
  if (state) rmSync(state, { recursive: true, force: true });
});

const items = menuItems;

test("menus offer only what this machine is set up for", async ({ page }) => {
  await reset(page);
  expect(await page.evaluate(() => fetch("/api/host").then((r) => r.json()).then((h) => h.features))).toEqual({
    labs: true,
    dev: true,
    blocks: false,
    vms: false,
    studio: false,
    // Not joined to a control with a block domain (#150).
    block_channels: false,
    // Its blocks' frames may come with the hub's grants (#1001).
    block_grants: true,
    // `labs` in flags.json is every flag (#665), and keeps guest ssh on as
    // Guest SSH access, a sharing setting (native #205).
    guest_ssh: true,
    // People through control may type here until the machine says not
    // (Arugula #1194), which the machine menu shows.
    remote_input: true,
    // The Overview's Start may start a chief of staff here (Arugula #1341).
    chief_of_staff: true,
    flags: ["sandbox-providers", "studio", "chant-workspaces", "agent-delegation", "call-transcriber"],
  });
  const [term] = await panes(page);
  const hidden = ["New VM pane on the right", "New VM tab", "Sandboxes…", "Open a studio app…"];

  // A pane's menu.
  await paneEl(page, term).click({ button: "right", position: { x: 60, y: 60 } });
  await expect(page.getByRole("menuitem", { name: "Split right" })).toBeVisible();
  let got = await items(page);
  for (const h of hidden) expect(got).not.toContain(h);
  expect(got).toContain("Open a port…");
  expect(got).toContain("Open in editor");
  await page.keyboard.press("Escape");

  // The session menu, a tab's and the + button's.
  for (const open of [
    () => page.locator("[data-crumb-menu]").click(),
    () => page.locator("[data-tab-id]").first().click({ button: "right" }),
    () => page.locator(".new-tab").click({ button: "right" }),
  ]) {
    await open();
    await expect(page.getByRole("menuitem").first()).toBeVisible();
    got = await items(page);
    for (const h of hidden) expect(got).not.toContain(h);
    await page.keyboard.press("Escape");
  }

  // Sharing says nothing about VMs it has no way to make (#208).
  await page.getByRole("button", { name: "Share session" }).click();
  await expect(page.locator("[data-share-note]")).toHaveText(
    "People you share with see its panes but can't open their own here. Unless this machine is in their team, even people who drive ask you before typing in its panes. An owner here owns the session, not the machine.",
  );
  // Escape closes it (#551).
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-share-note]")).toBeHidden();
});

test("Open a port… and Open in editor say how to turn block sites on", async ({ page }) => {
  await reset(page);
  const [term] = await panes(page);
  for (const [item, anchor] of [
    ["Open a port…", "#browser-blocks-on-ports"],
    ["Open in editor", "#editor-blocks"],
  ]) {
    await paneEl(page, term).click({ button: "right", position: { x: 60, y: 60 } });
    await (await menuItem(page, item)).click();
    const note = page.locator("[data-setup-notice]");
    await expect(note).toContainText("--block-listen");
    await expect(note.getByRole("link")).toHaveAttribute("href", new RegExp(`^https://docs\\.arugula\\.io/advanced/${anchor}$`));
    // No port asked for, no error, nothing opened.
    await expect(page.locator(".prompt input")).toHaveCount(0);
    await page.getByRole("button", { name: "OK", exact: true }).click();
    await expect(note).toHaveCount(0);
    expect(await panes(page)).toEqual([term]);
  }
  expect(await page.evaluate(() => window.__arugula.client.error)).toBeNull();
});
