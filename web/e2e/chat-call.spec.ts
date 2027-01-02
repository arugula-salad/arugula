// A thread's voice call (Arugula #1921): the 📞 in a room's head starts or
// joins its call, and the call bar shows who's in it and who's talking,
// mute, leave and "Transcribed", with a banner on joining. Two people in
// one call, one person in two tabs (never a silent kick, #1900's live
// test), and a disconnect that says why with Rejoin. A transcribed call
// (Arugula #1922): its transcriber is nobody in it, its lines show live by
// speaker, and anyone pauses and resumes it for everyone. A character on
// the call (Arugula #2002): its owner adds it, everyone sees it, push-to-ask
// reaches the worker, and anyone removes it.
//
// On chat's fixture page (chat-page.tsx, a fake control) with a real
// LiveKit: a local `livekit-server`, no real keys. It runs with a key and
// secret made for the run, passed in its environment, and this spec mints
// the tokens control would (cloud#521's: an identity per join, and whose it
// is in the metadata, `{kind, id, account, zone, chat_room}`). Chrome's fake microphone (a beep) is each
// browser's. Skipped where `livekit-server` isn't installed (`brew install
// livekit`, or LIVEKIT_SERVER=path), except in CI: the e2e shards install
// one and set ARUGULA_REQUIRE_LIVEKIT, so there it fails (Arugula #2026).

import { spawn, execFileSync, type ChildProcess } from "node:child_process";
import { createHmac, randomBytes } from "node:crypto";
import { createSocket } from "node:dgram";
import { existsSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join as joinPath } from "node:path";
import { devices, expect, test, type Browser, type BrowserContextOptions, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { closeContexts } from "./helpers";

const P = "prj_aaaa0002";
const GENERAL = "ch_00000001";

function livekitServer(): string | null {
  if (process.env.LIVEKIT_SERVER) return process.env.LIVEKIT_SERVER;
  try {
    return execFileSync("which", ["livekit-server"], { encoding: "utf8" }).trim() || null;
  } catch {
    return null;
  }
}
const BIN = livekitServer();

const REQUIRED = !!process.env.ARUGULA_REQUIRE_LIVEKIT;

test.skip(!BIN && !REQUIRED, "needs livekit-server (brew install livekit, or LIVEKIT_SERVER=path)");

/** What every fake microphone says: a steady tone, loud enough that LiveKit
 * hears someone talking (Chrome's own fake beeps are too short for that).
 * Made before the browser starts, so at load; the same bytes every time. */
function tone(): string {
  const file = joinPath(tmpdir(), "arugula-e2e-call-tone.wav");
  if (existsSync(file)) return file;
  const rate = 16_000;
  const n = rate * 4;
  const wav = Buffer.alloc(44 + n * 2);
  wav.write("RIFF", 0);
  wav.writeUInt32LE(36 + n * 2, 4);
  wav.write("WAVEfmt ", 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(rate, 24);
  wav.writeUInt32LE(rate * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write("data", 36);
  wav.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) wav.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 300 * i) / rate) * 20_000), 44 + i * 2);
  writeFileSync(file, wav);
  return file;
}
test.use({
  launchOptions: {
    env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: "unix:path=/nonexistent" },
    // A fake microphone, allowed, and played without a click; and the page
    // (served by the test daemon) may reach LiveKit on another loopback
    // port, which Chrome's local network access check would refuse.
    args: [
      "--use-fake-ui-for-media-stream",
      "--use-fake-device-for-media-stream",
      ...(BIN ? [`--use-file-for-fake-audio-capture=${tone()}`] : []),
      "--autoplay-policy=no-user-gesture-required",
      "--disable-features=LocalNetworkAccessChecks",
    ],
  },
});
test.afterAll(closeContexts);

const tcpPort = () =>
  new Promise<number>((done) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const port = (s.address() as { port: number }).port;
      s.close(() => done(port));
    });
  });
const udpPort = () =>
  new Promise<number>((done) => {
    const s = createSocket("udp4").bind(0, "127.0.0.1", () => {
      const port = s.address().port;
      s.close(() => done(port));
    });
  });

let lk: ChildProcess | undefined;
let url = "";
let http = "";
const KEY = `e2e${randomBytes(4).toString("hex")}`;
const SECRET = randomBytes(32).toString("hex");
// A LiveKit room name per run, as control would make one per thread.
const RUN = randomBytes(3).toString("hex");

test.beforeAll(async () => {
  if (!BIN) throw new Error("ARUGULA_REQUIRE_LIVEKIT is set and there's no livekit-server (scripts/ci-livekit-server)");
  const [port, tcp, udp] = [await tcpPort(), await tcpPort(), await udpPort()];
  const config = [`port: ${port}`, "rtc:", `  tcp_port: ${tcp}`, `  udp_port: ${udp}`, "  use_external_ip: false", "logging:", "  level: warn"].join("\n");
  // The key pair in its environment, never its arguments.
  lk = spawn(BIN, ["--bind", "127.0.0.1", "--node-ip", "127.0.0.1", "--config-body", config], { env: { ...process.env, LIVEKIT_KEYS: `${KEY}: ${SECRET}` }, stdio: ["ignore", "ignore", process.env.E2E_LIVEKIT_LOG ? "inherit" : "ignore"] });
  url = `ws://127.0.0.1:${port}`;
  http = `http://127.0.0.1:${port}`;
  await expect.poll(async () => (await fetch(http).catch(() => null))?.ok ?? false, { timeout: 15_000 }).toBe(true);
});

test.afterAll(() => {
  lk?.kill();
});

const b64 = (o: unknown) => Buffer.from(JSON.stringify(o)).toString("base64url");
function jwt(claims: Record<string, unknown>): string {
  const now = Math.floor(Date.now() / 1000);
  const head = `${b64({ alg: "HS256", typ: "JWT" })}.${b64({ iss: KEY, nbf: now - 5, exp: now + 600, ...claims })}`;
  return `${head}.${createHmac("sha256", SECRET).update(head).digest("base64url")}`;
}

const lkRoom = (room: string) => `e2e-${RUN}-${room}`;

/** A browser signed in as `account`: control's answer to a room's call is
 * minted here, one identity per join. */
type Characters = (method: string, room: string, key: string | null) => Promise<[number, unknown]>;

async function person(
  browser: Browser,
  account: string,
  name: string,
  joins: string[] = [],
  transcribed = true,
  characters?: Characters,
  device: BrowserContextOptions = { viewport: { width: 1440, height: 900 } },
  guided?: Pick<GuidedControl, "answer" | "pages">,
): Promise<Page> {
  const context = await browser.newContext({ ...device, permissions: ["microphone"] });
  if (characters) await context.exposeFunction("__fxCharacters", characters);
  if (guided) await context.exposeFunction("__fxGuided", guided.answer);
  await context.exposeFunction("__fxCall", (room: string) => {
    const identity = `account:${account}:${randomBytes(4).toString("hex")}`;
    joins.push(identity);
    const token = jwt({
      sub: identity,
      name,
      metadata: JSON.stringify({ kind: "account", id: account, account, zone: "team:tm_1", chat_room: room }),
      // A person may send data: push-to-ask, and pausing the transcript.
      video: { room: lkRoom(room), roomJoin: true, canPublish: true, canSubscribe: true, canPublishData: true, canPublishSources: ["microphone"] },
    });
    return { url, room: lkRoom(room), token, identity, name, expires_at: Date.now() + 600_000, transcribed };
  });
  const page = await context.newPage();
  guided?.pages.push(page);
  const body = await fixturePage("./chat-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/chat/${GENERAL}`);
  await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
  return page;
}

const bar = (page: Page) => page.locator(`[data-room-view] [data-call="${GENERAL}"]`);
const who = (page: Page, account: string) => bar(page).locator(`[data-call-person="${account}"]`);

/** Control's RoomService, as an admin: what a server-side kick looks like. */
async function removeFromRoom(room: string, identity: string) {
  const res = await fetch(`${http}/twirp/livekit.RoomService/RemoveParticipant`, {
    method: "POST",
    headers: { Authorization: `Bearer ${jwt({ video: { room, roomAdmin: true } })}`, "Content-Type": "application/json" },
    body: JSON.stringify({ room, identity }),
  });
  expect(res.ok).toBe(true);
}

async function join(page: Page) {
  await page.locator(`[data-room-view="${GENERAL}"] [data-call-start]`).click();
  await expect(bar(page)).toHaveAttribute("data-call-phase", "on", { timeout: 15_000 });
}

test("two people in one call: each hears the other, sees who's talking, mute and leave, and the call says it's transcribed", async ({ browser }) => {
  test.setTimeout(90_000);
  const sam = await person(browser, "acct_a", "Sam");
  const jake = await person(browser, "acct_b", "Jake");
  await join(sam);
  // The banner says the call is transcribed until it's closed; the bar keeps saying so.
  await expect(bar(sam).locator("[data-call-banner]")).toContainText("transcribed");
  await expect(bar(sam).locator("[data-call-transcribed]")).toHaveText(/Transcribed/);
  await bar(sam).locator("[data-call-banner-ok]").click();
  await expect(bar(sam).locator("[data-call-banner]")).toHaveCount(0);
  await expect(sam.locator(`[data-call-start="${GENERAL}"]`)).toHaveAttribute("aria-pressed", "true");

  await join(jake);
  await expect(bar(jake).locator("[data-call-banner]")).toBeVisible();
  for (const page of [sam, jake]) {
    await expect(bar(page).locator("[data-call-people]")).toHaveAttribute("data-call-people", "2", { timeout: 15_000 });
    // Everyone else's audio plays: one element for the one other person.
    await expect(page.locator("audio[data-call-audio]")).toHaveCount(1, { timeout: 15_000 });
  }
  await expect(who(jake, "acct_a")).toHaveAttribute("title", /^Sam/);
  // Chrome's fake microphone beeps: Jake sees Sam talking, a ring and in words.
  await expect(who(jake, "acct_a")).toHaveAttribute("data-speaking", "true", { timeout: 20_000 });
  await expect(bar(jake).locator("[data-call-talking]")).toContainText("Sam");

  // Sam mutes: Jake sees it.
  await bar(sam).locator("[data-call-mute]").click();
  await expect(bar(sam).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "muted");
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "true");
  await bar(sam).locator("[data-call-mute]").click();
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "false");

  // Away from the room, the call is a dock on the page, which goes back to it.
  await sam.locator('[data-chat-room="ch_00000002"]').click();
  await expect(sam.locator(`[data-call-dock="${GENERAL}"]`)).toBeVisible();
  await sam.locator("[data-call-dock] [data-call-open]").click();
  await expect(bar(sam)).toBeVisible();
  await expect(sam.locator("[data-call-dock]")).toHaveCount(0);

  // Jake leaves: his bar goes, and Sam's call has one.
  await bar(jake).locator("[data-call-leave]").click();
  await expect(bar(jake)).toHaveCount(0);
  await expect(jake.locator("audio[data-call-audio]")).toHaveCount(0);
  await expect(bar(sam).locator("[data-call-people]")).toHaveAttribute("data-call-people", "1");
  await expect(sam.locator("audio[data-call-audio]")).toHaveCount(0);
  await bar(sam).locator("[data-call-leave]").click();
});

// The dock (Arugula #2385): at first top right, under the bar, where it
// covers no composer, so the room's box takes a click and typing; dragged
// by its line, with a mouse or a finger, it snaps to the nearest corner,
// and the corner is kept through a reload. Its ⋯ moves it by key.
for (const [on, device] of [
  ["desktop", undefined],
  ["a phone at 390px", { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true }],
] as const) {
  test(`the call's dock covers no composer, and is dragged to a corner it keeps, on ${on} (Arugula #2385)`, async ({ browser }) => {
    test.setTimeout(90_000);
    const sam = await person(browser, "acct_a", "Sam", [], false, undefined, device);
    const dock = sam.locator(`[data-call-dock="${GENERAL}"]`);
    const away = async () => {
      await join(sam);
      // A phone's room takes the screen: back to the list, in the page.
      if (device) await sam.evaluate((to) => (history.pushState(null, "", to), dispatchEvent(new PopStateEvent("popstate"))), `/p/${P}/chat`);
      const row = sam.locator('[data-chat-room="ch_00000002"]');
      await (device ? row.tap() : row.click());
      await expect(sam.locator('[data-room-view="ch_00000002"]')).toBeVisible();
      await expect(dock).toBeVisible({ timeout: 15_000 });
    };
    await away();
    await expect(dock).toHaveAttribute("data-call-dock-corner", "top-right");
    // Under the page's top bar, where chat's search is, when it has one.
    const top = sam.locator("[data-top]");
    if (await top.isVisible()) expect((await dock.boundingBox())!.y).toBeGreaterThanOrEqual((await top.boundingBox())!.y + (await top.boundingBox())!.height);

    // The composer is clear of it, and takes a click and typing.
    const box = sam.locator('[data-room-view="ch_00000002"]').getByRole("textbox", { name: "Message #design" });
    const [d, b] = [(await dock.boundingBox())!, (await box.boundingBox())!];
    expect(d.y + d.height <= b.y || b.y + b.height <= d.y || d.x + d.width <= b.x || b.x + b.width <= d.x, "the dock overlaps the composer").toBe(true);
    await box.click();
    await sam.keyboard.type("still typing");
    await expect(box).toHaveValue("still typing");

    // Dragged by "On the call" toward the bottom left, it snaps there and
    // stays docked (the drag isn't a click on it).
    const grip = (await dock.locator("[data-call-open]").boundingBox())!;
    const [x, y] = [grip.x + grip.width / 2, grip.y + grip.height / 2];
    const { width, height } = sam.viewportSize()!;
    const [tx, ty] = [Math.min(x, width * 0.3), height * 0.75];
    if (device) {
      const cdp = await sam.context().newCDPSession(sam);
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
      for (let i = 1; i <= 10; i++) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: x + ((tx - x) * i) / 10, y: y + ((ty - y) * i) / 10 }] });
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    } else {
      await sam.mouse.move(x, y);
      await sam.mouse.down();
      await sam.mouse.move(tx, ty, { steps: 10 });
      await sam.mouse.up();
    }
    await expect(dock).toHaveAttribute("data-call-dock-corner", "bottom-left");
    await expect(dock).not.toHaveAttribute("data-call-dock-dragging");
    const after = (await dock.boundingBox())!;
    expect(after.x).toBeLessThan(width / 2);
    expect(after.y + after.height).toBeGreaterThan(height - 40);

    // A reload ends the call; the next one's dock is where it was put.
    await sam.goto(`/p/${P}/chat/${GENERAL}`);
    await expect(sam.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    await away();
    await expect(dock).toHaveAttribute("data-call-dock-corner", "bottom-left");

    // Its ⋯ moves it back by key.
    await dock.locator("[data-call-dock-menu]").focus();
    await sam.keyboard.press("Enter");
    await expect(sam.locator('[data-call-dock-to="top-right"]')).toBeVisible();
    await sam.locator('[data-call-dock-to="top-right"]').focus();
    await sam.keyboard.press("Enter");
    await expect(dock).toHaveAttribute("data-call-dock-corner", "top-right");
    await dock.locator("[data-call-leave]").click();
  });
}

test("one person in two tabs is two joins, shown once, and neither is kicked; the newest speaks, and Use this device takes it back (Arugula #2153)", async ({ browser }) => {
  test.setTimeout(90_000);
  const laptop = await person(browser, "acct_a", "Sam");
  const phone = await person(browser, "acct_a", "Sam");
  const jake = await person(browser, "acct_b", "Jake");
  await join(jake);
  await join(laptop);
  await expect(bar(laptop).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await join(phone);
  for (const page of [laptop, phone]) {
    await expect(bar(page).locator("[data-call-people]")).toHaveAttribute("data-call-people", "2");
    await expect(who(page, "acct_a")).toHaveAttribute("data-joins", "2", { timeout: 15_000 });
  }
  /** How many microphones Sam's joins publish, as Jake hears them. */
  const sams = () => jake.evaluate(() => document.querySelectorAll('audio[data-call-audio^="account:acct_a:"]').length);

  // The phone, newest, speaks; the laptop's microphone goes off, and it
  // says so with Use this device. Jake hears Sam once.
  const elsewhere = (page: Page) => bar(page).locator("[data-call-elsewhere]");
  await expect(elsewhere(laptop)).toContainText("You're on the call on another device", { timeout: 15_000 });
  await expect(bar(laptop).locator("[data-call-mute]")).toHaveCount(0);
  await expect(elsewhere(phone)).toHaveCount(0);
  await expect(bar(phone).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await expect.poll(sams, { timeout: 15_000 }).toBe(1);
  // Jake, a different person, keeps his microphone and his say.
  await expect(elsewhere(jake)).toHaveCount(0);
  await expect(bar(jake).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await expect(who(laptop, "acct_b")).toHaveAttribute("data-muted", "false");
  // Both of Sam's joins still hear Jake.
  for (const page of [laptop, phone]) await expect(page.locator('audio[data-call-audio^="account:acct_b:"]')).toHaveCount(1, { timeout: 15_000 });

  // Use this device on the laptop takes it back: the phone goes quiet.
  await elsewhere(laptop).locator("[data-call-use-here]").click();
  await expect(elsewhere(laptop)).toHaveCount(0);
  await expect(bar(laptop).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await expect(elsewhere(phone)).toContainText("You're on the call on another device", { timeout: 15_000 });
  await expect(bar(phone).locator("[data-call-mute]")).toHaveCount(0);
  await expect.poll(sams, { timeout: 15_000 }).toBe(1);
  await expect(bar(jake).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");

  // A moment later all are still on: no DUPLICATE_IDENTITY.
  await laptop.waitForTimeout(1_000);
  for (const page of [laptop, phone, jake]) await expect(bar(page)).toHaveAttribute("data-call-phase", "on");
  // The laptop leaves: the phone says so, and takes the microphone back.
  await bar(laptop).locator("[data-call-leave]").click();
  await expect(who(phone, "acct_a")).toHaveAttribute("data-joins", "1");
  await expect(elsewhere(phone)).toContainText("Your other device left the call");
  await elsewhere(phone).locator("[data-call-use-here]").click();
  await expect(bar(phone).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "false", { timeout: 15_000 });
  await bar(phone).locator("[data-call-leave]").click();
  await bar(jake).locator("[data-call-leave]").click();
});

test("a disconnect is loud: it says why, and Rejoin joins again", async ({ browser }) => {
  test.setTimeout(60_000);
  // The identities control gave Sam's joins.
  const joins: string[] = [];
  const sam = await person(browser, "acct_a", "Sam", joins);
  await join(sam);
  await removeFromRoom(lkRoom(GENERAL), joins.at(-1)!);
  const ended = sam.locator(`[data-room-view] [data-call="${GENERAL}"][data-call-phase="ended"]`);
  await expect(ended).toBeVisible({ timeout: 15_000 });
  await expect(ended).toHaveAttribute("role", "alert");
  await expect(ended.locator("[data-call-ended]")).toHaveText("You were removed from the call.");
  await ended.locator("[data-call-rejoin]").click();
  await expect(bar(sam)).toHaveAttribute("data-call-phase", "on", { timeout: 15_000 });
  await bar(sam).locator("[data-call-leave]").click();
  await expect(bar(sam)).toHaveCount(0);
});

test("a call that isn't transcribed says nothing of it: no banner, no indicator", async ({ browser }) => {
  test.setTimeout(60_000);
  const sam = await person(browser, "acct_a", "Sam", [], false);
  await join(sam);
  await expect(bar(sam).locator("[data-call-people]")).toHaveAttribute("data-call-people", "1");
  await expect(bar(sam).locator("[data-call-banner], [data-call-transcribed]")).toHaveCount(0);
  await bar(sam).locator("[data-call-leave]").click();
});

type Transcriber = { join(url: string, token: string): Promise<void>; say(account: string, text: string): Promise<void> };

test("one person alone on a call mutes and unmutes, and is transcribed (Arugula #2041)", async ({ browser }) => {
  test.setTimeout(60_000);
  const sam = await person(browser, "acct_a", "Sam");
  await join(sam);
  await expect(bar(sam).locator("[data-call-people]")).toHaveAttribute("data-call-people", "1");
  const mute = bar(sam).locator("[data-call-mute]");
  await expect(mute).toHaveAttribute("data-call-mute", "on");
  await mute.click();
  await expect(mute).toHaveAttribute("data-call-mute", "muted");
  await expect(who(sam, "acct_a")).toHaveAttribute("data-muted", "true");
  await mute.click();
  await expect(mute).toHaveAttribute("data-call-mute", "on");
  await expect(who(sam, "acct_a")).toHaveAttribute("data-muted", "false");
  // The `u` key does the same.
  await sam.keyboard.press("u");
  await expect(mute).toHaveAttribute("data-call-mute", "muted");
  await sam.keyboard.press("u");
  await expect(mute).toHaveAttribute("data-call-mute", "on");
  await expect(bar(sam).locator("[data-call-no-mic]")).toHaveCount(0);

  // Alone, what Sam says is still written down.
  const worker = await transcriber(browser);
  await expect(bar(sam).locator("[data-call-transcript]")).toBeVisible({ timeout: 15_000 });
  await expect
    .poll(() => worker.evaluate(() => (window as unknown as { __transcriber: Transcriber }).__transcriber.say("acct_a", "A note to self.").then(() => true, () => false)), { timeout: 15_000 })
    .toBe(true);
  await expect(bar(sam).locator('[data-call-line="me"]')).toHaveText("You: A note to self.");
  await bar(sam).locator("[data-call-leave]").click();
  await worker.context().close();
});

test("a card raised for you during a call shows on its bar: Approve answers it there, and it goes (Arugula #2331)", async ({ browser }) => {
  test.setTimeout(60_000);
  const sam = await person(browser, "acct_a", "Sam");
  await join(sam);
  await expect(bar(sam).locator("[data-call-card]")).toHaveCount(0);
  // The chief of staff raises a card for Sam: control's Inbox has it, and its stream says so.
  const answered: { path: string; body: unknown }[] = [];
  let waiting = true;
  await sam.context().exposeFunction("__fxInbox", (method: string, path: string, body: unknown): [number, unknown] => {
    if (method === "POST") {
      answered.push({ path, body });
      waiting = false;
      return [200, {}];
    }
    const items = waiting
      ? [{
          id: "prp_2331", kind: "approval", group: "asks", counts: true, title: "Start an agent on #2330",
          from: { agent: "ses_chief", machine: "m_1", name: "Chief of staff" },
          subject: { type: "card", id: "prp_2331", url: `/p/${P}/chat/${GENERAL}`, project: P, room: GENERAL, seq: 1 },
          answer: { via: "card", options: ["Approve", "Deny"] }, since: Date.now(),
        }]
      : [];
    return [200, { entries: [], items, count: items.length, by_project: { [P]: items.length }, handled: 0 }];
  });
  await sam.evaluate(() => window.__fx.live({ type: "inbox", count: 1, by_project: {}, changed: ["prp_2331"] }));
  const card = bar(sam).locator('[data-call-card="prp_2331"]');
  await expect(card).toContainText("Waiting on you: Start an agent on #2330", { timeout: 10_000 });
  await expect(card.locator("[data-call-card-open]")).toBeVisible();
  // The bar's actions stay on one row beside it.
  await expect(bar(sam).locator(".chat-call-actions > button")).not.toHaveCount(0);
  await card.locator("[data-call-card-approve]").click();
  await expect.poll(() => answered.length).toBe(1);
  expect(answered[0]).toEqual({ path: "/api/inbox/prp_2331", body: { choice: "Approve" } });
  await expect(card).toHaveCount(0);
  await bar(sam).locator("[data-call-leave]").click();
});

/** Keep each microphone track the page opens, newest last, so a test can
 * play the phone stopping it. */
async function keepMics(page: Page) {
  await page.evaluate(() => {
    const md = navigator.mediaDevices;
    const open = md.getUserMedia.bind(md);
    const w = window as unknown as { __mics: MediaStreamTrack[] };
    w.__mics = [];
    md.getUserMedia = async (c) => {
      const s = await open(c);
      w.__mics.push(...s.getAudioTracks());
      return s;
    };
  });
}

test("a phone that stops the mic when its screen locks: you see it paused with Resume, the others see you muted and why, and Resume opens it again (Arugula #2222)", async ({ browser }) => {
  test.setTimeout(90_000);
  const sam = await person(browser, "acct_a", "Sam");
  const jake = await person(browser, "acct_b", "Jake");
  await keepMics(sam);
  await join(sam);
  await join(jake);
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "false", { timeout: 15_000 });

  // The screen locks: the page is hidden and iOS mutes the microphone's
  // track; then it's unlocked.
  await sam.evaluate(() => {
    const mic = (window as unknown as { __mics: MediaStreamTrack[] }).__mics.at(-1)!;
    Object.defineProperty(mic, "muted", { configurable: true, get: () => true });
    mic.dispatchEvent(new Event("mute"));
    const show = (state: string) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
      document.dispatchEvent(new Event("visibilitychange"));
    };
    show("hidden");
    show("visible");
  });
  await expect(bar(sam).locator("[data-call-mic-paused]")).toContainText("Your mic paused when the screen locked.");
  await expect(bar(sam).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "muted");
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "true", { timeout: 15_000 });
  await expect(who(jake, "acct_a")).toHaveAttribute("data-paused", "true");
  await expect(bar(jake).locator("[data-call-others-paused]")).toContainText("Sam's mic paused when their phone locked");

  // Resume opens a new microphone and unmutes it, for everyone.
  await bar(sam).locator("[data-call-resume]").click();
  await expect(bar(sam).locator("[data-call-mic-paused]")).toHaveCount(0);
  await expect(bar(sam).locator("[data-call-mute]")).toHaveAttribute("data-call-mute", "on");
  await expect.poll(() => sam.evaluate(() => (window as unknown as { __mics: MediaStreamTrack[] }).__mics.at(-1)!.readyState)).toBe("live");
  expect(await sam.evaluate(() => (window as unknown as { __mics: MediaStreamTrack[] }).__mics.length)).toBeGreaterThan(1);
  await expect(who(jake, "acct_a")).toHaveAttribute("data-muted", "false", { timeout: 15_000 });
  await expect(who(jake, "acct_a")).toHaveAttribute("data-paused", "false");
  await expect(bar(jake).locator("[data-call-others-paused]")).toHaveCount(0);
  // Sam is heard again.
  await expect(who(jake, "acct_a")).toHaveAttribute("data-speaking", "true", { timeout: 20_000 });
  await bar(jake).locator("[data-call-leave]").click();
  await bar(sam).locator("[data-call-leave]").click();
});

test("a microphone that can't open says why, and Unmute tries again (Arugula #2041)", async ({ browser }) => {
  test.setTimeout(60_000);
  const sam = await person(browser, "acct_a", "Sam", [], false);
  // The browser refuses the microphone, as a person's "Block" does, until
  // they allow it.
  await sam.evaluate(() => {
    const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    (window as unknown as { __micBlocked: boolean }).__micBlocked = true;
    navigator.mediaDevices.getUserMedia = (c) => ((window as unknown as { __micBlocked: boolean }).__micBlocked ? Promise.reject(new DOMException("Permission denied", "NotAllowedError")) : real(c));
  });
  await join(sam);
  const mute = bar(sam).locator("[data-call-mute]");
  await expect(mute).toHaveAttribute("data-call-mute", "muted");
  await expect(bar(sam).locator("[data-call-no-mic]")).toContainText("Your microphone is blocked");
  await mute.click();
  await expect(bar(sam).locator("[data-call-no-mic]")).toContainText("Your microphone is blocked");
  await sam.evaluate(() => ((window as unknown as { __micBlocked: boolean }).__micBlocked = false));
  await mute.click();
  await expect(mute).toHaveAttribute("data-call-mute", "on");
  await expect(bar(sam).locator("[data-call-no-mic]")).toHaveCount(0);
  await expect(who(sam, "acct_a")).toHaveAttribute("data-muted", "false");
  await expect(bar(sam).locator("[data-call-mic-settings]")).toHaveCount(0);
  await bar(sam).locator("[data-call-leave]").click();
});

test("in the desktop app on macOS, a microphone macOS has off says so and opens its settings (Arugula #2045)", async ({ browser }) => {
  test.setTimeout(60_000);
  const sam = await person(browser, "acct_a", "Sam", [], false);
  // The app on macOS (crates/desktop/src/mic.rs), as its init script and
  // commands would be, with the microphone off for it in System Settings:
  // WebKit refuses getUserMedia.
  await sam.evaluate(() => {
    const w = window as unknown as { __arugulaApp: unknown; __TAURI__: unknown; __invoked: string[] };
    w.__invoked = [];
    w.__arugulaApp = { name: "Arugula", platform: "macos" };
    w.__TAURI__ = { core: { invoke: async (cmd: string) => (w.__invoked.push(cmd), cmd === "mic_access" ? "denied" : undefined) } };
    navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException("Permission denied", "NotAllowedError"));
  });
  await join(sam);
  await expect(bar(sam).locator("[data-call-no-mic]")).toContainText("macOS has the microphone off for Arugula");
  await bar(sam).locator("[data-call-mic-settings]").click();
  await expect.poll(() => sam.evaluate(() => (window as unknown as { __invoked: string[] }).__invoked.filter((c) => c.startsWith("mic_")))).toEqual(["mic_access", "mic_settings"]);
  await bar(sam).locator("[data-call-leave]").click();
});

/** A machine's transcriber in GENERAL's call, as control's token for it
 * would be (kind `transcriber`: it hears, sends data and sets its own
 * attributes, and publishes no audio), played by a stand-in page. */
async function transcriber(browser: Browser): Promise<Page> {
  const page = await (await browser.newContext()).newPage();
  const body = await fixturePage("./call-transcriber-page.tsx");
  await page.route(/\/call-transcriber-fixture$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/call-transcriber-fixture");
  await expect(page.locator("body[data-ready]")).toHaveCount(1);
  const token = jwt({
    sub: `transcriber:dust:${randomBytes(4).toString("hex")}`,
    name: "Transcript · dust",
    metadata: JSON.stringify({ kind: "transcriber", id: "dust", owner: "acct_a", zone: "team:tm_1", chat_room: GENERAL, lease: "cwk_1" }),
    video: { room: lkRoom(GENERAL), roomJoin: true, canPublish: false, canPublishSources: [], canSubscribe: true, canPublishData: true, canUpdateOwnMetadata: true },
  });
  await page.evaluate(([u, t]) => (window as unknown as { __transcriber: Transcriber }).__transcriber.join(u!, t!), [url, token]);
  return page;
}

test("a transcribed call: its transcriber is nobody in it, lines show live by speaker, and anyone pauses and resumes it for everyone", async ({ browser }) => {
  test.setTimeout(90_000);
  const sam = await person(browser, "acct_a", "Sam");
  const jake = await person(browser, "acct_b", "Jake");
  await join(sam);
  await join(jake);
  const worker = await transcriber(browser);
  for (const page of [sam, jake]) {
    await expect(bar(page).locator("[data-call-transcript]")).toBeVisible({ timeout: 15_000 });
    await expect(bar(page).locator("[data-call-people]")).toHaveAttribute("data-call-people", "2");
    await expect(bar(page).locator("[data-call-transcribed]")).toBeVisible();
  }

  // A line from Sam's microphone: Jake sees it as Sam's, Sam as his own.
  await expect
    .poll(() => worker.evaluate(() => (window as unknown as { __transcriber: Transcriber }).__transcriber.say("acct_a", "Ship it Thursday.").then(() => true, () => false)), { timeout: 15_000 })
    .toBe(true);
  await expect(bar(jake).locator('[data-call-line="Sam"]')).toHaveText("Sam: Ship it Thursday.");
  await expect(bar(sam).locator('[data-call-line="me"]')).toHaveText("You: Ship it Thursday.");

  // Jake pauses it: everyone's bar says so, by name.
  await bar(jake).locator("[data-call-pause]").click();
  for (const page of [sam, jake]) {
    await expect(bar(page).locator("[data-call-paused]")).toHaveText(/paused by Jake/);
    await expect(bar(page).locator("[data-call-transcribed]")).toHaveCount(0);
    await expect(bar(page).locator("[data-call-pause]")).toHaveAttribute("data-call-pause", "paused");
  }
  // Sam resumes it.
  await bar(sam).locator("[data-call-pause]").click();
  for (const page of [sam, jake]) {
    await expect(bar(page).locator("[data-call-transcribed]")).toBeVisible();
    await expect(bar(page).locator("[data-call-paused]")).toHaveCount(0);
  }
  await bar(jake).locator("[data-call-leave]").click();
  await bar(sam).locator("[data-call-leave]").click();
  // Its stand-in leaves too: a later call in the room has its own.
  await worker.context().close();
});

test("a character on the call: its owner adds it, everyone sees it, push-to-ask reaches the worker, it can't hear while paused, and anyone removes it", async ({ browser }) => {
  test.setTimeout(90_000);
  type Row = { key: string; name: string; template: string; owner_name: string; mine: boolean; on: boolean };
  let on = false;
  let talker: Page | undefined;
  const asked: string[] = [];
  // Control, as cloud#531 answers: Sam's own Chief to Sam; to anyone, the
  // character on the call. Adding brings its talker into the call.
  const control =
    (account: string): Characters =>
    async (method, _room, key) => {
      asked.push(`${account} ${method}${key ? ` ${key}` : ""}`);
      const chief = (mine: boolean): Row => ({ key: "chr_1", name: "Chief", template: "cos", owner_name: "Sam", mine, on });
      if (method === "GET") return [200, { characters: account === "acct_a" ? [chief(true)] : on ? [chief(false)] : [] }];
      if (method === "POST") {
        if (account !== "acct_a") return [404, { error: "not yours to add" }];
        talker = await (await browser.newContext()).newPage();
        const body = await fixturePage("./call-transcriber-page.tsx");
        await talker.route(/\/call-transcriber-fixture$/, (r) => r.fulfill({ contentType: "text/html", body }));
        await talker.goto("/call-transcriber-fixture");
        const token = jwt({
          sub: `character:chr_1:${randomBytes(4).toString("hex")}`,
          name: "Chief",
          metadata: JSON.stringify({ kind: "character", id: "chr_1", owner: "acct_a", zone: "team:tm_1", chat_room: GENERAL }),
          video: { room: lkRoom(GENERAL), roomJoin: true, canPublish: true, canPublishSources: ["microphone"], canSubscribe: true, canPublishData: false },
        });
        await talker.evaluate(([u, t]) => (window as unknown as { __transcriber: { connect(u: string, t: string): Promise<void> } }).__transcriber.connect(u!, t!), [url, token]);
        on = true;
        return [200, chief(true)];
      }
      on = false;
      await talker?.evaluate(() => (window as unknown as { __transcriber: { leave(): Promise<void> } }).__transcriber.leave());
      return [200, chief(account === "acct_a")];
    };
  const sam = await person(browser, "acct_a", "Sam", [], true, control("acct_a"));
  const jake = await person(browser, "acct_b", "Jake", [], true, control("acct_b"));
  await join(sam);
  await join(jake);
  const worker = await transcriber(browser);
  await expect(bar(sam).locator("[data-call-transcript]")).toBeVisible({ timeout: 15_000 });

  // Only Sam, its owner, is offered it.
  await expect(bar(sam).locator('[data-call-add="chr_1"]')).toHaveText("Add Chief");
  await expect(bar(jake).locator("[data-call-add]")).toHaveCount(0);
  await bar(sam).locator('[data-call-add="chr_1"]').click();
  expect(asked).toContain("acct_a POST chr_1");
  for (const page of [sam, jake]) await expect(bar(page).locator('[data-call-character="chr_1"]')).toBeVisible({ timeout: 15_000 });
  await expect(bar(sam).locator("[data-call-add]")).toHaveCount(0);

  // Holding "Hold to ask Chief" tells the worker, down then up. Held, it's
  // pressed and says "Listening…", unlike hovered (#2054), and lets go
  // of both on release, by mouse or Space.
  const ask = bar(jake).locator("[data-call-ask]");
  const looks = () => ask.evaluate((b) => getComputedStyle(b).backgroundColor);
  await expect(ask).toHaveAccessibleName("Hold to ask Chief");
  await expect(ask).toHaveText("Hold to ask Chief");
  await ask.hover();
  const hovered = await looks();
  await jake.mouse.down();
  await expect(ask).toHaveAttribute("data-call-ask", "held");
  await expect(ask).toHaveAttribute("aria-pressed", "true");
  await expect(ask).toHaveAccessibleName("Listening…");
  await expect(ask).toHaveText("Listening…");
  expect(await looks()).not.toBe(hovered);
  await jake.mouse.up();
  await expect(ask).toHaveAttribute("aria-pressed", "false");
  await expect(ask).toHaveAccessibleName("Hold to ask Chief");
  expect(await looks()).toBe(hovered);
  const asks = () => worker.evaluate(() => (window as unknown as { __transcriber: { asks(): string[] } }).__transcriber.asks());
  await expect.poll(asks, { timeout: 10_000 }).toEqual(["Jake:down", "Jake:up"]);
  await ask.focus();
  await jake.keyboard.down(" ");
  await expect(ask).toHaveAttribute("aria-pressed", "true");
  await expect(ask).toHaveAccessibleName("Listening…");
  await jake.keyboard.up(" ");
  await expect(ask).toHaveAttribute("aria-pressed", "false");
  await expect.poll(asks, { timeout: 10_000 }).toEqual(["Jake:down", "Jake:up", "Jake:down", "Jake:up"]);

  // Jake turns Chief's voice off for himself (#2066): only Chief's audio
  // stops playing on his page, Sam's plays on, and on again is at once.
  await talker!.evaluate(() => (window as unknown as { __transcriber: { speak(): Promise<void> } }).__transcriber.speak());
  const chiefAudio = jake.locator('audio[data-call-voice="chr_1"]');
  const samAudio = jake.locator("audio[data-call-audio^='account:acct_a:']");
  await expect(chiefAudio).toHaveCount(1, { timeout: 15_000 });
  await expect(samAudio).toHaveCount(1);
  const voices = bar(jake).locator("[data-call-voices]");
  await expect(voices).toHaveText("Chief's voice: On");
  await voices.click();
  await expect(voices).toHaveAttribute("data-call-voices", "off");
  await expect(voices).toHaveAttribute("aria-pressed", "true");
  await expect(voices).toHaveText("Chief's voice: Off");
  await expect(chiefAudio).toHaveCount(0);
  await expect(samAudio).toHaveCount(1);
  await expect(bar(sam).locator("[data-call-voices]")).toHaveAttribute("data-call-voices", "on");
  await expect(sam.locator('audio[data-call-voice="chr_1"]')).toHaveCount(1);
  await voices.click();
  await expect(chiefAudio).toHaveCount(1);
  expect(await chiefAudio.evaluate((el) => (el as HTMLAudioElement).paused)).toBe(false);
  // Off is remembered: Jake's next join starts with Chief quiet.
  await voices.click();
  await bar(jake).locator("[data-call-leave]").click();
  await join(jake);
  await expect(bar(jake).locator("[data-call-voices]")).toHaveAttribute("data-call-voices", "off", { timeout: 15_000 });
  await expect(samAudio).toHaveCount(1, { timeout: 15_000 });
  await expect(chiefAudio).toHaveCount(0);
  await bar(jake).locator("[data-call-voices]").click();
  await expect(chiefAudio).toHaveCount(1);

  // Paused, Chief hears nothing, and the bar says so.
  await bar(sam).locator("[data-call-pause]").click();
  for (const page of [sam, jake]) await expect(bar(page).locator('[data-call-unheard="chr_1"]')).toHaveText("Chief can't hear you while paused");
  await expect(bar(jake).locator("[data-call-ask]")).toHaveCount(0);
  await bar(sam).locator("[data-call-pause]").click();

  // Jake, not its owner, removes it from its face's menu.
  await bar(jake).locator('[data-call-character="chr_1"]').click();
  await jake.locator('[data-call-remove="chr_1"]').click();
  expect(asked).toContain("acct_b DELETE chr_1");
  for (const page of [sam, jake]) await expect(bar(page).locator('[data-call-character="chr_1"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(bar(sam).locator('[data-call-add="chr_1"]')).toBeVisible();
  await bar(jake).locator("[data-call-leave]").click();
  await bar(sam).locator("[data-call-leave]").click();
  await worker.context().close();
  await talker?.context().close();
});

test("a character asked on says it's joining at once, why once it's slow, on which machine, and while it reads its notes (Arugula #2285, #2303)", async ({ browser }) => {
  test.setTimeout(90_000);
  let on = false;
  let machine: { stage: string; machine_name: string } | undefined;
  // Control, as cloud answers: the add comes back at once, and the
  // character's machine brings its talker on later, saying how it's going.
  const control: Characters = async (method) => {
    if (method === "POST") on = true;
    const chief = { key: "chr_1", name: "Chief", template: "cos", owner_name: "Sam", mine: true, on, ...(machine ? { joining: machine } : {}) };
    return [200, method === "GET" ? { characters: [chief] } : chief];
  };
  const sam = await person(browser, "acct_a", "Sam", [], true, control);
  await join(sam);
  const joining = bar(sam).locator('[data-call-joining="chr_1"]');
  await expect(joining).toHaveCount(0);
  await bar(sam).locator('[data-call-add="chr_1"]').click();
  await expect(joining).toHaveText("Chief is joining…", { timeout: 1_000 });
  // No call worker in the call yet: its machine is getting ready.
  await expect(joining).toHaveText("Chief is joining: getting its machine ready…", { timeout: 8_000 });
  // Its machine says it's still warming up after an update, and control
  // says the room changed (Arugula #2303).
  machine = { stage: "warming", machine_name: "dust" };
  await sam.evaluate((room) => window.__fx.live({ type: "room", room }), GENERAL);
  await expect(joining).toHaveText("Chief is joining: getting ready on dust (first call after an update)…", { timeout: 8_000 });
  await expect(joining).toHaveAttribute("data-call-joining-stage", "warming");
  machine = { stage: "starting", machine_name: "dust" };
  await sam.evaluate((room) => window.__fx.live({ type: "room", room }), GENERAL);
  await expect(joining).toHaveText("Chief is joining: starting on dust…", { timeout: 8_000 });
  const worker = await transcriber(browser);
  await expect(joining).toHaveText("Chief is joining…", { timeout: 15_000 });

  // Its talker on, before its notes are in; then on with them.
  const talker = await (await browser.newContext()).newPage();
  const body = await fixturePage("./call-transcriber-page.tsx");
  await talker.route(/\/call-transcriber-fixture$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await talker.goto("/call-transcriber-fixture");
  const token = jwt({
    sub: `character:chr_1:${randomBytes(4).toString("hex")}`,
    name: "Chief",
    metadata: JSON.stringify({ kind: "character", id: "chr_1", owner: "acct_a", zone: "team:tm_1", chat_room: GENERAL }),
    video: { room: lkRoom(GENERAL), roomJoin: true, canPublish: true, canPublishSources: ["microphone"], canSubscribe: true, canPublishData: false, canUpdateOwnMetadata: true },
  });
  type Talker = { connect(u: string, t: string): Promise<void>; stage(s: string): Promise<void> };
  await talker.evaluate(
    async ([u, t]) => {
      const fx = (window as unknown as { __transcriber: Talker }).__transcriber;
      await fx.connect(u!, t!);
      await fx.stage("reading");
    },
    [url, token],
  );
  await expect(joining).toHaveText("Chief is reading its notes…", { timeout: 15_000 });
  await talker.evaluate(() => (window as unknown as { __transcriber: Talker }).__transcriber.stage(""));
  await expect(joining).toHaveCount(0, { timeout: 15_000 });
  await expect(bar(sam).locator('[data-call-character="chr_1"]')).toBeVisible();
  await bar(sam).locator("[data-call-leave]").click();
  await worker.context().close();
  await talker.context().close();
});

/** A talker joining `GENERAL`'s call as character `id`, called `name`. */
async function talkerFor(browser: Browser, id: string, name: string): Promise<Page> {
  const talker = await (await browser.newContext()).newPage();
  const body = await fixturePage("./call-transcriber-page.tsx");
  await talker.route(/\/call-transcriber-fixture$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await talker.goto("/call-transcriber-fixture");
  const token = jwt({
    sub: `character:${id}:${randomBytes(4).toString("hex")}`,
    name,
    metadata: JSON.stringify({ kind: "character", id, owner: "acct_a", zone: "team:tm_1", chat_room: GENERAL }),
    video: { room: lkRoom(GENERAL), roomJoin: true, canPublish: true, canPublishSources: ["microphone"], canSubscribe: true, canPublishData: false },
  });
  await talker.evaluate(([u, t]) => (window as unknown as { __transcriber: { connect(u: string, t: string): Promise<void> } }).__transcriber.connect(u!, t!), [url, token]);
  return talker;
}

test("a board's lead on its channel's call: offered with why it can't join yet, then adding it swaps it for Chief (Arugula #2145)", async ({ browser }) => {
  test.setTimeout(90_000);
  const needsUpdate = "its machine needs an update";
  let cant: string | undefined = needsUpdate;
  let on: string | null = null;
  const talkers = new Map<string, Page>();
  const asked: string[] = [];
  // Control, as cloud's route answers in a board's channel: Sam's Chief
  // and Sam's lead of the board, named for it. One is on at a time: adding
  // one takes the other's talker off the call.
  const names: Record<string, string> = { chr_1: "Chief", chr_2: "Voice calls lead" };
  const row = (key: string) => ({
    key,
    name: names[key],
    template: key === "chr_1" ? "cos" : "lead",
    owner_name: "Sam",
    mine: true,
    on: on === key,
    cant: key === "chr_2" && on !== key ? cant : undefined,
  });
  const control: Characters = async (method, _room, key) => {
    asked.push(`${method}${key ? ` ${key}` : ""}`);
    if (method === "GET") return [200, { characters: [row("chr_1"), row("chr_2")] }];
    if (method === "POST" && key) {
      if (on) {
        await talkers.get(on)?.evaluate(() => (window as unknown as { __transcriber: { leave(): Promise<void> } }).__transcriber.leave());
        talkers.delete(on);
      }
      talkers.set(key, await talkerFor(browser, key, names[key]));
      on = key;
      return [200, row(key)];
    }
    return [404, { error: "no such character" }];
  };
  const sam = await person(browser, "acct_a", "Sam", [], true, control);
  await join(sam);
  const failed = bar(sam).locator("[data-call-character-failed]");

  // Both are offered; the lead says why it can't join yet, and pressing it
  // says so without asking control.
  const menu = bar(sam).locator('[data-call-add="menu"]');
  await expect(menu).toHaveText("Add a character");
  await menu.click();
  const leadItem = sam.locator('[data-call-add-item="chr_2"]');
  await expect(leadItem).toContainText("Voice calls lead");
  await expect(leadItem).toContainText(needsUpdate);
  await leadItem.click();
  await expect(failed).toContainText(`Voice calls lead can't join the call: ${needsUpdate}`);
  expect(asked.filter((a) => a.startsWith("POST"))).toEqual([]);
  await failed.getByRole("button", { name: "OK" }).click();

  // Its machine is updated. Chief joins first.
  cant = undefined;
  await bar(sam).locator("[data-call-leave]").click();
  await join(sam);
  await bar(sam).locator('[data-call-add="menu"]').click();
  await sam.locator('[data-call-add-item="chr_1"]').click();
  await expect(bar(sam).locator('[data-call-character="chr_1"]')).toBeVisible({ timeout: 15_000 });

  // Adding the lead swaps it in: Chief's face goes, the lead's comes, and
  // Chief is offered again.
  const addLead = bar(sam).locator('[data-call-add="chr_2"]');
  await expect(addLead).toHaveText("Add Voice calls lead");
  await addLead.click();
  expect(asked).toContain("POST chr_2");
  await expect(bar(sam).locator('[data-call-character="chr_2"]')).toBeVisible({ timeout: 15_000 });
  await expect(bar(sam).locator('[data-call-character="chr_1"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(bar(sam).locator('[data-call-add="chr_1"]')).toHaveText("Add Chief");

  // And back.
  await bar(sam).locator('[data-call-add="chr_1"]').click();
  await expect(bar(sam).locator('[data-call-character="chr_1"]')).toBeVisible({ timeout: 15_000 });
  await expect(bar(sam).locator('[data-call-character="chr_2"]')).toHaveCount(0, { timeout: 15_000 });
  await bar(sam).locator("[data-call-leave]").click();
  for (const t of talkers.values()) await t.context().close();
});

/** An Android phone, as Aaron's installed web app runs (Arugula #2083). */
const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
const PHONE: BrowserContextOptions = { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch };

for (const [on, device] of [
  ["desktop", undefined],
  ["an Android phone", PHONE],
] as const) {
  test(`a character that can't join says why in the bar, never nothing, on ${on} (#2083)`, async ({ browser }) => {
    test.setTimeout(60_000);
    const zone = "Chief can't join the call: the call's room dm_home isn't in this character's zone";
    let cant: string | undefined;
    const asked: string[] = [];
    // Control, as cloud's route answers: its 409 carries the daemon's refusal.
    const control: Characters = async (method, _room, key) => {
      asked.push(`${method}${key ? ` ${key}` : ""}`);
      if (method === "GET") return [200, { characters: [{ key: "chr_1", name: "Chief", template: "cos", owner_name: "Sam", mine: true, on: false, cant }] }];
      return [409, { error: zone }];
    };
    const sam = await person(browser, "acct_a", "Sam", [], true, control, device);
    // A finger on a phone, the mouse on a desktop.
    const press = (l: ReturnType<Page["locator"]>) => (device ? l.tap() : l.click());
    await join(sam);
    const failed = bar(sam).locator("[data-call-character-failed]");
    const add = bar(sam).locator('[data-call-add="chr_1"]');
    await expect(add).toBeInViewport();
    await press(add);
    await expect(failed).toContainText(zone);
    await expect(failed).toBeInViewport();
    expect(asked).toContain("POST chr_1");
    await press(failed.getByRole("button", { name: "OK" }));
    await expect(failed).toHaveCount(0);

    // One control says can't join now is pressable, and says why without asking.
    cant = "its machine is offline";
    await press(bar(sam).locator("[data-call-leave]"));
    await join(sam);
    await expect(add).toHaveAttribute("data-call-cant", "");
    await expect(add).toBeEnabled();
    const posts = asked.filter((a) => a.startsWith("POST")).length;
    await press(add);
    await expect(failed).toContainText("Chief can't join the call: its machine is offline");
    await expect(failed).toBeInViewport();
    expect(asked.filter((a) => a.startsWith("POST")).length).toBe(posts);
    await press(bar(sam).locator("[data-call-leave]"));
  });
}

/** Control's guided sessions (Arugula #2240, cloud#602's rules, kept
 * small): one room's, shared by every page on the call, each move told to
 * them all as `ChatLive::Guided`, as control's stream would. Its project's
 * Doc holds the script. `talker` moves it as a talker's step word would
 * (#2242), from no page. */
class GuidedControl {
  pages: Page[] = [];
  s: Record<string, any> | null = null;
  keys = new Map<string, unknown[]>();
  posted: Record<string, unknown>[] = [];
  static STEPS = [
    { id: "a1", title: "**Download** from arugula.io", see: "It downloads the dmg.", snag_if: "A sign-up wall." },
    { id: "a2", title: "Install and open the app", see: "One macOS question: Open.", snag_if: "A password prompt.", budget: 120 },
    { id: "a3", title: "Look at the first window", see: "Your work, newest first.", snag_if: "A sign-in page first." },
    { id: "a4", title: "Send a prompt", see: "It answers.", snag_if: "Over 2 min from a1." },
  ];

  answer = async (method: string, path: string, body: any): Promise<[number, unknown]> => {
    if (path === `/api/projects/${P}/docs`) return [200, { project: P, docs: [{ id: "pdc_kit", project: P, title: "Rehearsal kit", author: "acct_a" }], can_make: true }];
    if (path === `/api/projects/${P}/docs/pdc_kit`)
      return [200, { doc: { id: "pdc_kit", project: P, title: "Rehearsal kit", author: "acct_a" }, sections: [{ id: "s1", heading: "Why", intent: "", body: "", rev: 1 }, { id: "s2", heading: "Checklist", intent: "", body: "", rev: 1 }], assets: [] }];
    const m = /^\/api\/chat\/rooms\/([^/]+)\/guided(?:\/([^/?]+))?(\/moves|\/record)?(?:\?after=(\d+))?$/.exec(path);
    if (!m) return [404, { error: "not here" }];
    const [, room, id, moves, after] = m;
    if (method === "POST" && !id) return this.start(room!, body);
    if (!this.s || (id && id !== this.s.id)) return [404, { error: "this room has never had a guided session" }];
    if (moves === "/record") return this.record(method, body);
    if (moves) return this.move(body);
    return [200, { ...this.s, log: this.s.log.filter((e: { seq: number }) => e.seq > Number(after ?? 0)) }];
  };

  private start(room: string, body: any): [number, unknown] {
    this.posted.push(body);
    if (this.s && !this.s.ended_at) return [409, { error: `${this.s.id} is running`, reason: "guided_running" }];
    const was = body.continues ? this.s : null;
    const steps = was ? was.steps.map((x: any) => ({ ...x })) : GuidedControl.STEPS.map((x) => ({ ...x, state: "open" }));
    const first = steps.find((x: any) => x.state === "open" || x.state === "skipped") ?? steps[0];
    const now = Date.now();
    this.s = { id: `gds_${randomBytes(4).toString("hex")}`, room, project: P, title: body.title ?? was?.title ?? "Checklist", steps, current: first.id, started_at: now, runner: { kind: "chief_of_staff", name: "Sam's chief of staff" }, findings: {}, started_by: { kind: "account", id: "acct_a", name: "Sam" }, rev: 1, log: [], ...(was ? { continues: was.id } : {}) };
    this.entry("started", first.id, "", { kind: "account", id: "acct_a", name: "Sam" });
    this.tell();
    return [200, this.s];
  }

  private entry(kind: string, step: string | undefined, text: string, by: unknown) {
    const e = { seq: this.s!.log.length + 1, at: Date.now(), step, kind, text, by };
    this.s!.log.push(e);
    return e;
  }

  /** A move, as control's rules make it; its key answered again unchanged. */
  apply(op: any, by: unknown = { kind: "account", id: "acct_a", name: "Sam" }): unknown[] {
    const s = this.s!;
    const out: unknown[] = [];
    const ids = s.steps.map((x: { id: string }) => x.id);
    const at = ids.indexOf(s.current);
    const go = (to: string | undefined) => {
      s.current = to;
      if (to) out.push(this.entry("moved", to, "", by));
    };
    if (op.op === "go") go(op.step);
    if (op.op === "next" && (!op.from || op.from === s.current)) go(ids[at + 1]);
    if (op.op === "back" && (!op.from || op.from === s.current) && at > 0) go(ids[at - 1]);
    if (op.op === "mark") {
      const step = op.step ?? s.current;
      s.steps.find((x: { id: string }) => x.id === step).state = op.state;
      out.push(this.entry(op.state === "open" ? "reopened" : op.state, step, op.text ?? "", by));
      if (op.next && step === s.current) go(ids[at + 1]);
    }
    if (op.op === "log") out.push(this.entry(op.kind, op.step ?? s.current, op.text, by));
    if (op.op === "end") {
      s.ended_at = Date.now();
      out.push(this.entry("ended", s.current, "", by));
    }
    if (out.length) s.rev++;
    return out;
  }

  private move(body: any): [number, unknown] {
    if (this.s!.ended_at) return [409, { error: "this guided session has ended" }];
    const again = body.key ? this.keys.get(body.key) : undefined;
    const entries = again ?? this.apply(body);
    if (body.key && !again) this.keys.set(body.key, entries);
    if (entries.length && !again) this.tell();
    return [200, { session: { ...this.s, log: [] }, entries, ...(again ? { again: true } : {}) }];
  }

  /** Its screen recording (Arugula #2244): the person's Macs that cut
   * clips, and one picked, as control marks it once the Mac has the job. */
  private record(method: string, body: any): [number, unknown] {
    if (method === "GET") return [200, { machines: [{ id: "m_air", name: "jake-air" }] }];
    if (body.machine !== "m_air") return [409, { error: "that machine isn't online" }];
    this.s!.recording = { machine: body.machine, at: Date.now() };
    const entries = [this.entry("recording", this.s!.current, "", { kind: "account", id: "acct_a", name: "Sam" })];
    this.s!.rev++;
    this.tell();
    return [200, { session: { ...this.s, log: [] }, entries }];
  }

  /** `ChatLive::Guided` to every page on the call. */
  tell() {
    const ev = { type: "guided", room: this.s!.room, id: this.s!.id, rev: this.s!.rev };
    for (const page of this.pages) void page.evaluate((ev) => window.__fx.live(ev as never), ev).catch(() => {});
  }

  /** A talker's step word: a move from no page, told to them all. */
  talker(op: unknown) {
    this.apply(op, { kind: "character", id: "chr_1", name: "Chief" });
    this.tell();
  }
}

test("a guided session on the call: one starts it, both see the same step, and a tap or a talker's step word moves it for both, on a desktop and a phone (Arugula #2241)", async ({ browser }) => {
  test.setTimeout(120_000);
  const control = new GuidedControl();
  const sam = await person(browser, "acct_a", "Sam", [], true, undefined, undefined, control);
  const jake = await person(browser, "acct_b", "Jake", [], true, undefined, PHONE, control);
  await join(sam);
  await join(jake);
  const pane = (page: Page) => bar(page).locator("[data-guided]");
  const both = async (step: string) => {
    for (const page of [sam, jake]) await expect(pane(page)).toHaveAttribute("data-guided-step", step);
  };
  const state = (page: Page, step: string) => pane(page).locator(`[data-guided-go="${step}"]`);
  // A finger on the phone.
  const tap = (l: ReturnType<Page["locator"]>) => l.tap();

  // Sam starts one from the bar: Guided session…, the project's Doc, its section.
  await expect(pane(sam)).toHaveCount(0);
  await bar(sam).locator("[data-guided-start]").click();
  await sam.locator('[data-guided-doc="pdc_kit"]').click();
  await sam.locator('[data-guided-section="s2"]').click();
  expect(control.posted[0]).toMatchObject({ doc: "pdc_kit", project: P, section: "s2" });
  await both("a1");
  // Jake's phone shows it too, told by control's stream, with no Guided session… while it runs.
  await expect(bar(jake).locator("[data-guided-start]")).toHaveCount(0);
  await expect(pane(sam).locator("[data-guided-do]")).toHaveText("Download from arugula.io");
  await expect(pane(sam).locator("[data-guided-see]")).toContainText("It downloads the dmg.");
  await expect(pane(sam).locator("[data-guided-snag-if]")).toContainText("A sign-up wall.");
  await expect(pane(sam).locator("[data-guided-clock]")).toHaveText(/^\d+:\d\d$/);
  await expect(pane(jake).locator("[data-guided-current]")).toContainText("Step 1 of 4");

  // Sam records the screen on a Mac (Arugula #2244): both see it marked.
  await pane(sam).locator("[data-guided-record]").click();
  await sam.locator('[data-guided-record-on="m_air"]').click();
  await expect(pane(sam).locator("[data-guided-recording]")).toHaveText("● Recording on jake-air");
  await expect(pane(jake).locator('[data-guided-recording="m_air"]')).toBeVisible();
  await expect(pane(jake).locator("[data-guided-record]")).toHaveCount(0);
  await expect(pane(jake).locator("[data-guided-log]")).toContainText("Screen recording started");
  expect(control.posted[0]).toMatchObject({ title: "Rehearsal kit · Checklist" });
  // The phone's steps run across, marks and ids, in view.
  await expect(state(jake, "a4")).toBeVisible();

  // Next on the desktop, Back on the phone: both move.
  await pane(sam).locator("[data-guided-next]").click();
  await both("a2");
  await expect(pane(jake).locator("[data-guided-budget]")).toContainText("of 2:00");
  await tap(pane(jake).locator("[data-guided-back]"));
  await both("a1");
  // The key moves it too: "." is Next.
  await sam.locator("body").press(".");
  await both("a2");
  await sam.locator("body").press(",");
  await both("a1");

  // Passed with a note, from the phone: marked for both, the note in the log.
  await pane(jake).locator("[data-guided-note]").fill("It downloads fine");
  await tap(pane(jake).locator("[data-guided-pass]"));
  await both("a2");
  await expect(state(sam, "a1")).toHaveAttribute("data-state", "passed");
  await expect(pane(sam).locator("[data-guided-log]")).toContainText("Passed: It downloads fine");
  await expect(pane(jake).locator("[data-guided-note]")).toHaveValue("");

  // A snag stays on its step; a note alone marks nothing.
  await pane(sam).locator("[data-guided-note]").fill("A password prompt");
  await pane(sam).locator("[data-guided-snag]").click();
  await both("a2");
  await expect(state(jake, "a2")).toHaveAttribute("data-state", "snagged");
  await pane(sam).locator("[data-guided-note]").fill("took 40 s");
  await pane(sam).locator("[data-guided-note]").press("Enter");
  await expect(pane(jake).locator("[data-guided-log]")).toContainText("took 40 s");
  await expect(state(sam, "a2")).toHaveAttribute("data-state", "snagged");

  // Skipped stays in the list, and the talker's "passed" moves both past the end.
  await pane(sam).locator("[data-guided-next]").click();
  await both("a3");
  await pane(sam).locator("[data-guided-skip]").click();
  await both("a4");
  await expect(state(jake, "a3")).toHaveAttribute("data-state", "skipped");
  await expect(state(sam, "a3")).toHaveAttribute("title", /\(skipped\)$/);
  control.talker({ op: "mark", state: "passed", next: true });
  await both("");
  await expect(pane(sam).locator("[data-guided-log]")).toContainText("Chief");

  // At the end, the skipped step is offered again, and taken from the phone.
  for (const page of [sam, jake]) await expect(pane(page).locator("[data-guided-left]")).toHaveAttribute("data-guided-left", "1");
  await tap(pane(jake).locator('[data-guided-again="a3"]'));
  await both("a3");
  await pane(sam).locator("[data-guided-pass]").click();
  await expect(pane(jake).locator("[data-guided-left]")).toContainText("Every step has run");
  await expect(pane(sam).locator("[data-guided-tally]")).toHaveText("3 passed · 1 snag");

  // Away from the room, the dock still moves it for both.
  await sam.locator('[data-chat-room="ch_00000002"]').click();
  const dock = sam.locator(`[data-call-dock="${GENERAL}"] [data-guided]`);
  await expect(dock.locator("[data-guided-back]")).toBeVisible();
  // Shut in the dock, its line says where it is.
  await expect(dock.locator("[data-guided-where]")).toContainText("Step 4 of 4");
  await dock.locator("[data-guided-back]").click();
  await expect(dock).toHaveAttribute("data-guided-step", "a3");
  await expect(pane(jake)).toHaveAttribute("data-guided-step", "a3");
  await sam.locator("[data-call-dock] [data-call-open]").click();

  // End session: both see it ended, with its tally, and the one step left to run again.
  await pane(sam).locator("[data-guided-end]").click();
  for (const page of [sam, jake]) {
    await expect(bar(page).locator("[data-guided-ended]")).toContainText("3 passed · 1 snag");
    await expect(bar(page).locator("[data-guided-start]")).toBeVisible();
  }
  await bar(sam).locator("[data-call-leave]").click();
  await bar(jake).locator("[data-call-leave]").click();
});

test("a guided session with a character on the call: Hold to note, by pointer or a held t, tells the worker on its own topic, and goes when nobody can log it (Arugula #2257)", async ({ browser }) => {
  test.setTimeout(90_000);
  const guided = new GuidedControl();
  let on = false;
  let talker: Page | undefined;
  // Control, as the push-to-ask test's: Sam's own Chief, brought on by Add.
  const characters: Characters = async (method) => {
    const chief = { key: "chr_1", name: "Chief", template: "cos", owner_name: "Sam", mine: true, on };
    if (method === "GET") return [200, { characters: [chief] }];
    if (method === "POST") {
      talker = await talkerFor(browser, "chr_1", "Chief");
      on = true;
      return [200, { ...chief, on }];
    }
    on = false;
    await talker?.evaluate(() => (window as unknown as { __transcriber: { leave(): Promise<void> } }).__transcriber.leave());
    return [200, { ...chief, on }];
  };
  const sam = await person(browser, "acct_a", "Sam", [], true, characters, undefined, guided);
  await join(sam);
  const worker = await transcriber(browser);
  await expect(bar(sam).locator("[data-call-transcript]")).toBeVisible({ timeout: 15_000 });
  const pane = bar(sam).locator("[data-guided]");
  const hold = pane.locator("[data-guided-hold-note]");
  const heard = (which: "asks" | "notes") => worker.evaluate((w) => (window as unknown as { __transcriber: Record<string, () => string[]> }).__transcriber[w]!(), which);

  await bar(sam).locator("[data-guided-start]").click();
  await sam.locator('[data-guided-doc="pdc_kit"]').click();
  await sam.locator('[data-guided-section="s2"]').click();
  await expect(pane).toHaveAttribute("data-guided-step", "a1");
  // No character on the call: nobody to log it, so no key.
  await expect(hold).toHaveCount(0);
  await bar(sam).locator('[data-call-add="chr_1"]').click();
  await expect(bar(sam).locator('[data-call-character="chr_1"]')).toBeVisible({ timeout: 15_000 });

  // Held by the pointer: lit, "Noting…", then let go.
  await expect(hold).toHaveText(/^Hold to note/);
  await expect(hold).toHaveAttribute("aria-keyshortcuts", "t");
  await hold.hover();
  await sam.mouse.down();
  await expect(hold).toHaveAttribute("data-guided-hold-note", "held");
  await expect(hold).toHaveAttribute("aria-pressed", "true");
  await expect(hold).toHaveText(/^Noting…/);
  await sam.mouse.up();
  await expect(hold).toHaveAttribute("data-guided-hold-note", "up");
  await expect.poll(() => heard("notes"), { timeout: 10_000 }).toEqual(["Sam:down", "Sam:up"]);

  // Held by t, from anywhere on the page: down while held, up on release (n is the next need's, Arugula #2468).
  await sam.locator("body").click({ position: { x: 5, y: 5 } });
  await sam.keyboard.down("t");
  await expect(hold).toHaveAttribute("data-guided-hold-note", "held");
  await sam.keyboard.up("t");
  await expect(hold).toHaveAttribute("data-guided-hold-note", "up");
  await expect.poll(() => heard("notes"), { timeout: 10_000 }).toEqual(["Sam:down", "Sam:up", "Sam:down", "Sam:up"]);
  // A t typed in the note field is a letter, and push-to-ask never heard any of it.
  await pane.locator("[data-guided-note]").pressSequentially("to");
  await expect(pane.locator("[data-guided-note]")).toHaveValue("to");
  await expect(hold).toHaveAttribute("data-guided-hold-note", "up");
  // Long enough for a stray packet to have reached the worker.
  await sam.waitForTimeout(1_000);
  expect(await heard("notes")).toHaveLength(4);
  expect(await heard("asks")).toEqual([]);

  // Paused, the talker hears nothing: no key.
  await bar(sam).locator("[data-call-pause]").click();
  await expect(hold).toHaveCount(0);
  await bar(sam).locator("[data-call-pause]").click();
  await expect(hold).toBeVisible();
  await bar(sam).locator("[data-call-leave]").click();
  await worker.context().close();
  await talker?.context().close();
});

// The fullest bar (Arugula #2269): transcribed, Chief on, then a guided
// session with Record… and Hold to note. On a phone its actions wrap, every
// one on screen whole, Mute and Leave last; on a desktop they're one row.
for (const [on, device] of [
  ["desktop", undefined],
  ["an Android phone", PHONE],
] as const) {
  test(`the fullest call bar has every action on screen, on ${on} (Arugula #2269)`, async ({ browser }) => {
    test.setTimeout(90_000);
    const guided = new GuidedControl();
    let talker: Page | undefined;
    let chiefOn = false;
    const characters: Characters = async (method) => {
      const chief = { key: "chr_1", name: "Chief", template: "cos", owner_name: "Sam", mine: true, on: chiefOn };
      if (method === "POST") {
        talker = await talkerFor(browser, "chr_1", "Chief");
        chiefOn = true;
      }
      return [200, method === "GET" ? { characters: [chief] } : { ...chief, on: chiefOn }];
    };
    const sam = await person(browser, "acct_a", "Sam", [], true, characters, device, guided);
    const press = (l: ReturnType<Page["locator"]>) => (device ? l.tap() : l.click());
    await join(sam);
    const worker = await transcriber(browser);
    await expect(bar(sam).locator("[data-call-transcript]")).toBeVisible({ timeout: 15_000 });
    await press(bar(sam).locator('[data-call-add="chr_1"]'));
    await expect(bar(sam).locator("[data-call-ask]")).toBeVisible({ timeout: 15_000 });

    const line = bar(sam).locator(":scope > .chat-call-line");
    const allOnScreen = async (actions: ReturnType<Page["locator"]>, count: number) => {
      await expect(actions).toHaveCount(count);
      for (const a of await actions.all()) await expect(a).toBeInViewport({ ratio: 1 });
      // Nothing runs past the bar's edge, where body's overflow-x hides it.
      expect(await bar(sam).evaluate((b) => b.scrollWidth - b.clientWidth)).toBe(0);
    };
    const tops = async (actions: ReturnType<Page["locator"]>) => new Set(await actions.evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().top))));
    // Guided session…, Hold to ask Chief, Chief's voice, Pause transcript, Mute, Leave.
    const actions = line.locator(".chat-call-actions > button");
    await expect(line.locator("[data-guided-start]")).toBeVisible();
    await allOnScreen(actions, 6);
    if (!device) expect((await tops(actions)).size).toBe(1);
    // Mute and Leave come last, on the last row, side by side.
    const [mute, leave] = [bar(sam).locator("[data-call-mute]"), bar(sam).locator("[data-call-leave]")];
    const [m, l] = [(await mute.boundingBox())!, (await leave.boundingBox())!];
    expect(Math.round(m.y)).toBe(Math.round(l.y));
    expect(m.x).toBeLessThan(l.x);
    expect(Math.round(l.y)).toBe(Math.max(...(await tops(actions))));

    // A running session: its line's Back, Next, Hold to note, Record…, Steps.
    await press(bar(sam).locator("[data-guided-start]"));
    await press(sam.locator('[data-guided-doc="pdc_kit"]'));
    await press(sam.locator('[data-guided-section="s2"]'));
    const pane = bar(sam).locator("[data-guided]");
    await expect(pane).toHaveAttribute("data-guided-step", "a1");
    await expect(pane.locator("[data-guided-hold-note]")).toBeVisible();
    await allOnScreen(pane.locator(".guided-line .chat-call-actions > button"), 5);
    await allOnScreen(actions, 5);
    await press(bar(sam).locator("[data-call-leave]"));
    await worker.context().close();
    await talker?.context().close();
  });
}

test("on a control from before guided sessions, the call bar shows nothing of them and no error (Arugula #2241)", async ({ browser }) => {
  test.setTimeout(60_000);
  // One control answers the route with a bare 404 (no such route), the
  // other with a 405; a control with guided sessions but none on the room
  // says so in its words, and offers Guided session….
  const old = (status: number) => ({ pages: [] as Page[], answer: async (): Promise<[number, unknown]> => [status, null] });
  const none = { pages: [] as Page[], answer: async (): Promise<[number, unknown]> => [404, { error: "no such guided session" }] };
  for (const [control, guide] of [
    [old(404), 0],
    [old(405), 0],
    [none, 1],
  ] as const) {
    const sam = await person(browser, "acct_a", "Sam", [], true, undefined, undefined, control);
    await join(sam);
    await expect(bar(sam).locator("[data-call-mute]")).toBeVisible();
    await expect(bar(sam).locator("[data-guided-start]")).toHaveCount(guide);
    await expect(bar(sam).locator("[data-guided], [data-guided-failed], [data-call-character-failed]")).toHaveCount(0);
    await bar(sam).locator("[data-call-leave]").click();
    await sam.context().close();
  }
});
