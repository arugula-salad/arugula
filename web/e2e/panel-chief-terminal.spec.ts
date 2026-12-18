// The chief of staff's Agent in the agent panel (Arugula #2388, #2387), on the
// Overview's fixture (./overview-fixture.ts), where its machine `m_suite`
// is the suite's daemon, reached by the app's own client as another
// machine is. Control names the staff room's lead by its session alone, no
// pane, so the page finds its pane by its title, in a tab group it shares
// with other Claude Code terminals. Agent draws the lead's own TUI, never a
// neighbour's, and holds one link while it's open; a chief of staff that is
// an agent block is its block's own view, whatever runs beside it.
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { P, staffRoomOn } from "./overview-fixture";

test.use({
  permissions: ["local-network-access"],
  viewport: { width: 1440, height: 900 },
});

const fakeAgent = fileURLToPath(
  new URL("../../crates/daemon/tests/fake_acp.py", import.meta.url),
);
const panel = (page: Page) => page.locator("[data-kit=panel]");

/** Made-up Claude Code TUIs: a program called `claude` (so its pane reads as an agent's) that titles its terminal and says `marker`. */
let dir = "";
test.beforeAll(
  () => void (dir = mkdtempSync(join(tmpdir(), "arugula-e2e-chief-tui-"))),
);
test.afterAll(() => rmSync(dir, { recursive: true, force: true }));
function tui(name: string, title: string, marker: string): string {
  // A folder each, so each one's program is `claude`.
  const program = join(dir, name, "claude");
  mkdirSync(join(dir, name), { recursive: true });
  writeFileSync(
    program,
    `import time\nprint("\\x1b]0;${title}\\x07${marker}", flush=True)\nwhile True:\n    time.sleep(1)\n`,
  );
  chmodSync(program, 0o755);
  return `exec python3 ${program}`;
}

/** Run `cmd` in `pane` through the daemon's API, as another device would. */
const send = (page: Page, pane: number, cmd: string) =>
  page.evaluate(
    ({ pane, cmd }) =>
      fetch(`/api/panes/${pane}/send`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: cmd, enter: true }),
      }),
    { pane, cmd },
  );

/** The page's fleet's panes, as the panel reads them. */
const fleetPanes = (page: Page) =>
  page.evaluate(() =>
    (
      window as unknown as {
        __app: {
          fleet: {
            panes: {
              id: number;
              session: { id: number } | null;
              info: { title?: string; kind?: string };
            }[];
          };
        };
      }
    ).__app.fleet.panes.map((p) => ({
      id: p.id,
      session: p.session?.id,
      title: p.info.title,
      kind: p.info.kind,
    })),
  );

/** What the panel's own client to `m_suite` shows of a pane. */
const shown = (page: Page, pane: number) =>
  page.evaluate(
    (p) =>
      (
        window as unknown as {
          __live: {
            client(
              m: string,
            ): { panes: Map<number, { view: { text(): string } }> } | undefined;
          };
        }
      ).__live
        .client("m_suite")
        ?.panes.get(p)
        ?.view.text() ?? "",
    pane,
  );

/** The suite's first terminal, and a second split beside it in its tab group. */
async function twoInOneGroup(page: Page): Promise<[number, number]> {
  const term = await page.evaluate(
    () =>
      (
        window as unknown as {
          __app: { client: { state: { panes: { id: number }[] } } };
        }
      ).__app.client.state.panes[0]!.id,
  );
  const before = (await fleetPanes(page)).map((p) => p.id);
  await page.evaluate(
    (pane) =>
      (
        window as unknown as { __app: { client: { intent(i: unknown): void } } }
      ).__app.client.intent({ op: "split", pane, edge: "right" }),
    term,
  );
  let next = 0;
  await expect
    .poll(
      async () =>
        (next =
          (await fleetPanes(page)).find((p) => !before.includes(p.id))?.id ??
          0),
      { timeout: 15_000 },
    )
    .not.toBe(0);
  return [term, next];
}

test("a chief of staff in a terminal beside another Claude Code terminal: Agent draws its own TUI, on one link (Arugula #2388)", async ({
  page,
}) => {
  await staffRoomOn(page, null, ({ host }) => ({
    machine: "m_suite",
    machine_name: host,
    session: "Chief of staff · tidy up",
  }));
  const [neighbour, chief] = await twoInOneGroup(page);
  // The neighbour first in the group, as a tab group's first Claude Code terminal is.
  await send(page, neighbour, tui("neighbour", "Launch work", "NEIGHBOUR-TUI"));
  await send(
    page,
    chief,
    tui("chief", "Chief of staff · tidy up", "CHIEF-TUI"),
  );
  await expect
    .poll(
      async () =>
        (await fleetPanes(page))
          .filter((p) => [neighbour, chief].includes(p.id))
          .map((p) => [p.id, p.title, p.kind]),
      { timeout: 20_000 },
    )
    .toEqual([
      [neighbour, "Launch work", "agent"],
      [chief, "Chief of staff · tidy up", "agent"],
    ]);
  await expect(panel(page).locator("[data-panel-view]")).toHaveText(
    ["Chat", "Agent"],
    { timeout: 20_000 },
  );
  await panel(page).locator('[data-panel-view="agent"]').click();
  const well = panel(page).locator("[data-kit=well] [data-panel-terminal]");
  await expect(well).toHaveAttribute("data-panel-terminal", String(chief));
  await expect(well.locator(`[data-live-slot="${chief}"] .xterm`)).toBeVisible({
    timeout: 20_000,
  });
  await expect
    .poll(() => shown(page, chief), { timeout: 20_000 })
    .toContain("CHIEF-TUI");
  // It stays: the same pane and the same client, connected, a while later.
  const link = await page.evaluate(
    () =>
      (((
        window as unknown as {
          __live: { client(m: string): object | undefined };
        }
      ).__live.client("m_suite") as { __mark?: number } | undefined)!.__mark =
        1),
  );
  expect(link).toBe(1);
  await page.waitForTimeout(6_000);
  await expect(well).toHaveAttribute("data-panel-terminal", String(chief));
  expect(
    await page.evaluate(() => {
      const c = (
        window as unknown as {
          __live: {
            client(
              m: string,
            ): { __mark?: number; connected: boolean } | undefined;
          };
        }
      ).__live.client("m_suite");
      return [c?.__mark, c?.connected];
    }),
  ).toEqual([1, true]);
  expect(await shown(page, chief)).not.toContain("NEIGHBOUR-TUI");
});

test("a chief of staff that is an agent block, in a tab group with a Claude Code terminal: Agent is its own block, never the terminal (Arugula #2388, #2387)", async ({
  page,
}) => {
  await staffRoomOn(page, null, ({ host }) => ({
    machine: "m_suite",
    machine_name: host,
    session: `Chief of staff · ${P}`,
  }));
  const term = await page.evaluate(
    () =>
      (
        window as unknown as {
          __app: { client: { state: { panes: { id: number }[] } } };
        }
      ).__app.client.state.panes[0]!.id,
  );
  await send(page, term, tui("beside", "Launch work", "BESIDE-TUI"));
  const block = await page.evaluate(
    async ({ fakeAgent, term, P }) => {
      const config = {
        agent: "acp",
        command: ["python3", fakeAgent],
        cwd: "/tmp",
        title: "Chief of staff · Arugula",
        session: `Chief of staff · ${P}`,
      };
      const res = await fetch("/api/blocks", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ type: "agent", config, from_pane: term }),
      });
      return ((await res.json()) as { block: number }).block;
    },
    { fakeAgent, term, P },
  );
  await expect
    .poll(
      async () =>
        (await fleetPanes(page))
          .filter((p) => [term, block].includes(p.id))
          .map((p) => [p.id, p.kind]),
      { timeout: 20_000 },
    )
    .toEqual([
      [term, "agent"],
      [block, "agent"],
    ]);
  await expect(panel(page).locator('[data-ov-staff="dm_cos"]')).toBeVisible();
  await panel(page).locator('[data-panel-view="agent"]').click();
  const well = panel(page).locator("[data-kit=well] [data-panel-terminal]");
  await expect(well).toHaveAttribute("data-panel-terminal", String(block));
  await expect(well.locator(".agent .agent-composer")).toBeVisible({
    timeout: 20_000,
  });
  await expect(well.locator(".xterm")).toHaveCount(0);
});
