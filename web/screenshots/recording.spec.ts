// `just recording`: Arugula's launch recording (Arugula #1378), one
// continuous take on the screenshots' demo (./demo.ts) and Game night's
// team (./team.ts). Silent, about 45 s: the Overview, the Launch board,
// Priya's agent (a block named Claude Code) at work on #14, its commit
// approved from her phone, her laptop again with the commit made, and Jen,
// a teammate, watching it from her own laptop. It writes frames and their
// times (./take.ts); ./encode.sh makes the videos and GIFs from them.

import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { devices, expect, test } from "@playwright/test";
import { keyHeaders } from "../e2e/local-token";
import { open, paneEl, panes, ready } from "../e2e/helpers";
import { Demo, inApp, line, onCard, prompted, session, intent } from "./demo";
import { LAUNCH, P } from "./team";
import { bezel, type Cut, cursorScript, Hand, Screencast, tapScript } from "./take";

// REC_PORT moves the daemon (and its block port, the next one up).
const PORT = Number(process.env.REC_PORT ?? 7693);
const base = `http://127.0.0.1:${PORT}`;
// The frames and their lists, for ./encode.sh.
const out = process.env.REC_OUT ?? join(dirname(fileURLToPath(import.meta.url)), "../test-results/recording");
/** The desktop: 1440×810 CSS pixels at 2x, so 2880×1620, which encodes down to 1920×1080. */
const DESKTOP = { width: 1440, height: 810 };
/** The phone's screen in the video, in output pixels, centred. */
const PHONE_H = 900;

let demo: Demo;

test.use({ baseURL: base, permissions: ["local-network-access"], viewport: DESKTOP, deviceScaleFactor: 2 });

test.beforeAll(async () => {
  // A beat between the agent's steps, so its work reads at a person's pace.
  demo = new Demo(PORT, PORT + 2, { DEMO_ACP_PACE: "1.0" });
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  await demo.start();
});

test.afterAll(() => demo.stop());

/** xterm draws with the DOM renderer, as on a phone (see shots.spec.ts). */
function coarse() {
  const mm = window.matchMedia.bind(window);
  window.matchMedia = (q: string) => (q === "(pointer: coarse)" ? ({ ...mm(q), matches: true, media: q } as MediaQueryList) : mm(q));
}

const send = (id: number, text: string) =>
  fetch(`${base}/api/blocks/${id}/call/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text, files: [] }) });

test("the launch recording", async ({ page, browser }) => {
  test.setTimeout(240_000);
  await page.addInitScript(coarse);
  await page.addInitScript(cursorScript);

  // Priya's laptop: the launch session, a shell in the repo, and Claude
  // Code beside it on #14, on Launch.
  await open(page);
  const [shell] = await panes(page);
  await ready(page, shell);
  await intent(page, { op: "rename_session", session: await session(page), name: "launch" });
  await prompted(page, shell, 1);
  await line(page, shell, "cd ~/src/game-night && git status -sb");
  await prompted(page, shell, 2);
  await page.evaluate(async (shell) => {
    const config = { agent: "acp", command: "claude-code" };
    await window.__arugula.client.newAgent({ config, split: shell, from: shell } as never);
  }, shell);
  const agent = await page.evaluate(async () => {
    for (;;) {
      const a = window.__arugula.client.state!.panes.find((p) => p.type === "agent");
      if (a) return a.id;
      await new Promise((r) => setTimeout(r, 50));
    }
  });
  await onCard(page, agent);
  await fetch(`${base}/api/blocks/${agent}/call/set_title`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title: "Claude Code" }) });
  // Its first turn, before the take: what the card's drawer shows.
  await send(agent, "pick up #14");
  await page.evaluate(() => {
    sessionStorage.setItem("shots.mine", "idle");
    sessionStorage.setItem("shots.proposal", "open");
  });

  // Her phone, a Pixel 7 on the same daemon.
  const phoneContext = await browser.newContext({ ...devices["Pixel 7"], baseURL: base, permissions: ["local-network-access"], extraHTTPHeaders: keyHeaders });
  const phone = await phoneContext.newPage();
  await phone.addInitScript(coarse);
  await phone.addInitScript(tapScript);

  // The phone's bezel, at the size the video draws it.
  const phoneW = 2 * Math.round((PHONE_H * 412) / 915 / 2);
  const flat = await browser.newPage({ deviceScaleFactor: 1 });
  const frame = await bezel(flat, phoneW, PHONE_H, join(out, "bezel.png"));
  await flat.close();

  // The Overview.
  await inApp(page, `/p/${P}`, true, ["launch"]);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(`[data-ov-board="${LAUNCH}"]`)).toBeVisible();
  await page.waitForTimeout(2500);

  const hand = new Hand(page);
  const desk = new Screencast(page, join(out, "desktop"));
  const marks: Record<string, number> = {};
  const cuts: Cut[] = [];
  const mark = (name: string) => (marks[name] = Date.now() / 1000);
  /** A page load, cut from the video (or held on its first frame). */
  const cut = async (load: () => Promise<void>, hold = () => 0) => {
    const from = Date.now() / 1000;
    await load();
    cuts.push({ from, to: Date.now() / 1000, hold: hold() });
  };
  await desk.start();
  await page.mouse.move(760, 470);
  await page.waitForTimeout(300);
  mark("start");

  // 1. The Overview: hold, then to Launch.
  await page.waitForTimeout(2200);
  await hand.to(560, 470, 900);
  await page.waitForTimeout(500);
  mark("board");
  await hand.click(page.locator(`[data-ov-board="${LAUNCH}"] [data-ov-board-title]`).first(), 0.5, 0.5, 800);

  // 2. The board: hold, then #14's details, its agent live in the drawer.
  const row = page.locator('[data-board-row="row_14"]');
  await expect(row).toBeVisible({ timeout: 20_000 });
  await hand.to(600, 730, 900);
  await page.waitForTimeout(1200);
  mark("card");
  await hand.click(row.locator("button.board-more, [aria-haspopup]").first(), 0.5, 0.5, 1000);
  await page.waitForTimeout(450);
  await hand.click(page.getByRole("menuitem", { name: "Details" }), 0.25, 0.5, 500);
  await expect(page.locator(`[data-live-pane="${agent}"]`)).toBeVisible({ timeout: 20_000 });
  await hand.to(600, 730, 900);
  await page.waitForTimeout(1600);

  // 3. The agent at work, on Priya's machine, until it asks.
  await hand.click(page.locator("[data-board-live-open]").first(), 0.5, 0.5, 900);
  await page.waitForTimeout(250);
  await cut(async () => {
    await inApp(page, `/p/${P}/machines?pane=${agent}`);
    await expect(paneEl(page, agent)).toBeVisible({ timeout: 20_000 });
    await page.waitForTimeout(1000);
  });
  // Priya's go-ahead, and the work, live.
  await send(agent, "fix the flaky session test");
  mark("agent");
  const block = paneEl(page, agent);
  await hand.to(620, 520, 900);
  await expect(block.getByRole("button", { name: "Approve" })).toBeVisible({ timeout: 60_000 });
  await page.waitForTimeout(1500);

  // 4. Answered from her phone. A tab's layout fits the window that last
  // sized it, so the laptop lets go of the agent first: in the video its
  // last frame holds, dimmed, while the phone comes up over it, Approve is
  // tapped, and the phone goes; then the laptop again, the agent gone on.
  const phoneAt: Record<string, number> = {};
  const approve = paneEl(phone, agent).getByRole("button", { name: "Approve" });
  await cut(
    async () => {
      await page.goto("about:blank");
      await inApp(phone, `/p/${P}/machines?pane=${agent}`);
      await expect(approve).toBeVisible({ timeout: 20_000 });
      await phone.waitForTimeout(800);
      const cam = new Screencast(phone, join(out, "phone"));
      await cam.start();
      phoneAt.start = Date.now() / 1000;
      await phone.waitForTimeout(1900);
      await approve.tap();
      phoneAt.tap = Date.now() / 1000;
      await expect(paneEl(phone, agent).locator(".agent-msg").last()).toContainText("Committed", { timeout: 20_000 });
      await phone.waitForTimeout(2300);
      phoneAt.end = Date.now() / 1000;
      await cam.stop(phoneAt.start, phoneAt.end);
      await phone.goto("about:blank");
      await inApp(page, `/p/${P}/machines?pane=${agent}`);
      await expect(block.locator(".agent-msg").last()).toContainText("Committed", { timeout: 20_000 });
      await page.waitForTimeout(1000);
    },
    () => phoneAt.end - phoneAt.start,
  );
  mark("back");
  await page.waitForTimeout(2200);

  // 5. Jen, watching from her laptop: Launch, and #14's live session.
  await cut(async () => {
    await page.evaluate(() => {
      sessionStorage.setItem("shots.as", "jen");
      sessionStorage.removeItem("shots.proposal");
      sessionStorage.setItem("shots.mine", "idle");
      sessionStorage.setItem("rec.cursor", "[900, 700]");
    });
    await inApp(page, `/p/${P}/boards/${LAUNCH}`);
    await expect(row).toBeVisible({ timeout: 20_000 });
    await page.waitForTimeout(1500);
  });
  mark("teammate");
  await page.waitForTimeout(1500);
  await hand.click(row.locator("button.board-more, [aria-haspopup]").first(), 0.5, 0.5, 1000);
  await page.waitForTimeout(450);
  await hand.click(page.getByRole("menuitem", { name: "Details" }), 0.25, 0.5, 500);
  await page.waitForTimeout(600);
  await hand.to(600, 730, 900);
  await page.waitForTimeout(3200);
  mark("end");
  await desk.stop(marks.start, marks.end, cuts);
  await phoneContext.close();

  // For ./encode.sh: each beat's start in the video (seconds, cuts taken
  // out and holds put in), and the phone's place.
  const video = (t: number) => t - marks.start + cuts.filter((c) => c.from < t).reduce((n, c) => n + c.hold - (Math.min(c.to, t) - c.from), 0);
  const phoneIn = video(cuts.find((c) => c.hold)!.from);
  writeFileSync(
    join(out, "take.env"),
    [
      ...Object.entries(marks).map(([k, t]) => `AT_${k.replace(/[A-Z]/g, (c) => "_" + c).toUpperCase()}=${video(t).toFixed(3)}`),
      `AT_PHONE=${phoneIn.toFixed(3)}`,
      `AT_TAP=${(phoneIn + phoneAt.tap - phoneAt.start).toFixed(3)}`,
      `PHONE_FOR=${(phoneAt.end - phoneAt.start).toFixed(3)}`,
      `PHONE_W=${phoneW}`,
      `PHONE_H=${PHONE_H}`,
      `PHONE_X=${(1920 - phoneW) / 2}`,
      `PHONE_Y=${Math.round((1080 - PHONE_H) / 2)}`,
      `BEZEL_PAD=${frame.pad + frame.margin}`,
    ].join("\n") + "\n",
  );
});
