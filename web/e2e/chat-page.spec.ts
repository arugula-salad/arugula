// Chat on the kit (Lift 6c, Arugula #1485): in the app's frame, three
// columns (the rooms and the stream as one section, the thread or Details
// as another), each room a kit Row, the room the bar's last step, and your
// presence behind your picture. On a fixture page with no daemon
// (chat-page.tsx): the platform page itself over a fake control.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { prepare, settle, THEMES } from "./a11y";
import { fixturePage } from "./fixture-page";
import { pixel7 } from "./phones";
import { phone390, threadScrolls } from "./thread-scroll";

const P = "prj_aaaa0002";
const GENERAL = "ch_00000001";
const AGENTS = "ob_00000001";

async function open(page: Page, path: string) {
  const body = await fixturePage("./chat-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
}

const box = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!;

test.describe("computer", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("A call's summary (Arugula #1923): what was decided and what's open, its proposals one click each as you, what the call already did linked (#2060), one that can't be made as plain text (#2067), and the transcript a jump away", async ({ page }) => {
    await open(page, `/p/${P}/chat/ch_00000004`);
    const card = page.locator('[data-call-summary="2"]');
    await expect(card.locator("[data-summary-heading]")).toHaveText("Call summary · 14 min · Jake, Sam");
    await expect(card.locator('[data-summary-section="decided"] li')).toHaveText(["Ship it Thursday."]);
    await expect(card.locator('[data-summary-section="questions"] li')).toHaveText(["Who tells support?", "How long is the window? · answered: #58"]);
    await expect(card.locator('[data-summary-section="questions"] a[href="/issues/iss_58"]')).toHaveText("#58");
    // Filed while the call ran (Arugula #2060): its link, and nothing to click.
    const filed = card.locator('[data-proposal="p3"][data-proposal-done="already"]');
    await expect(filed).toContainText("Filed as #58");
    await expect(filed.locator('a[href="/issues/iss_58"]')).toHaveText("Play a tone when Chief joins");
    await expect(filed.locator("[data-proposal-make], [data-proposal-dismiss]")).toHaveCount(0);
    const issue = card.locator('[data-proposal="p1"]');
    const ask = card.locator('[data-proposal="p2"]');
    const support = card.locator('[data-proposal="p4"]');
    // It names where it goes (Arugula #2067).
    await expect(issue.locator("[data-proposal-make]")).toHaveText("Make this issue in Arugula");
    // A channel has no board row for an ask, so control says Sam can't make
    // it: plain text, never a button that can only fail (Arugula #2067).
    await expect(ask).toHaveAttribute("data-proposal-plain", "true");
    await expect(ask).toContainText("Do we need a flag?");
    await expect(ask.locator("[data-proposal-make], [data-proposal-dismiss]")).toHaveCount(0);
    expect(await page.evaluate(() => window.__fx.proposed)).toEqual([]);

    await issue.locator("[data-proposal-make]").click();
    await expect(card.locator('[data-proposal="p1"][data-proposal-done="made"]')).toContainText("Made by you · #77");
    await expect(card.locator('[data-proposal="p1"] a[href="/issues/iss_77"]')).toHaveText("Write the release notes");
    await support.locator("[data-proposal-dismiss]").click();
    await expect(card.locator('[data-proposal="p4"][data-proposal-done="dismissed"]')).toContainText("Dismissed by you");
    expect(await page.evaluate(() => window.__fx.proposed)).toEqual([
      { room: "ch_00000004", seq: 2, id: "p1", make: true },
      { room: "ch_00000004", seq: 2, id: "p4", make: false },
    ]);

    await expect(card.locator("[data-summary-transcript]")).toHaveText("Read the transcript");
    await card.locator("[data-summary-transcript]").click();
    await expect(page.locator('[data-msg="1"]')).toBeInViewport();
  });

  test("A call is one item (Arugula #2219): live with who's on it and Join, then how long it ran, who was on it and its summary, with its transcript and hand-offs in its thread, not the room", async ({ page }) => {
    await open(page, `/p/${P}/chat/dm_00000002`);
    const ended = page.locator('[data-call-item="2"]');
    await expect(ended.locator("[data-call-item-heading]")).toHaveText("Call · 14 min · Sam and Mira");
    await expect(ended).toContainText("ended");
    await expect(ended.locator("[data-call-item-join]")).toHaveCount(0);
    // Its summary is on it, made through the summary's own post.
    await expect(ended.locator('[data-call-summary="5"] [data-summary-section="decided"] li')).toHaveText(["No flag."]);
    // What the call posted isn't loose in the room.
    for (const seq of [3, 4, 5]) await expect(page.locator(`[data-msg="${seq}"]`)).toHaveCount(0);
    await expect(ended.locator("[data-thread-footer]")).toContainText("3 replies");

    // The call on now: who's on it, as the room says, and Join.
    const live = page.locator('[data-call-item="6"]');
    await expect(live).toHaveAttribute("data-call-item-on", "");
    await expect(live.locator("[data-call-item-heading]")).toHaveText("Call · Mira");
    await expect(live).toContainText("live");
    await expect(live.locator("[data-call-item-join]")).toHaveText("Join");

    // Read the transcript opens the call's thread.
    await ended.locator("[data-summary-transcript]").click();
    await expect(page.locator('[data-msg="3"]')).toBeVisible();
    await expect(page.locator('[data-msg="3"]')).toContainText("No flag.");
    await expect(page.locator('[data-msg="4"]')).toContainText("Request from the call");
  });

  test("Chat is the frame's: the room is the bar's last step, each room a kit row, and no head or presence row of its own", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await expect(page.locator("[data-app-path]")).toHaveText(/Arugula ▾\s*Chat\s*#general/);
    const row = page.locator(`[data-chat-room="${GENERAL}"]`);
    await expect(row).toHaveAttribute("data-kit", "row");
    await expect(row.locator("a.k-row-line")).toHaveAttribute("aria-current", "page");
    await expect(row.locator("a.k-row-line")).toHaveAttribute("href", new RegExp(`/chat/${GENERAL}`));
    // Unread is a heavier title; Activity, Saved and Threads are rows too.
    await expect(page.locator('[data-chat-room="ch_00000003"]')).toHaveAttribute("data-bold", "true");
    for (const top of ["activity", "saved", "threads"]) await expect(page.locator(`[data-chat-${top}]`)).toHaveAttribute("data-kit", "row");
    await expect(page.locator(".chat-side-head, [data-chat-you]")).toHaveCount(0);
    // ⋯ sits beside search, in Chat's own root.
    await page.locator("[data-chat-control] [data-chat-workspace]").click();
    await expect(page.getByRole("menuitem", { name: "Mark all as read" })).toBeVisible();
    // A click opens a room in place; the bar follows.
    await page.keyboard.press("Escape");
    await page.locator('[data-chat-room="ch_00000002"]').click();
    await expect(page.locator('[data-room-view="ch_00000002"]')).toBeVisible();
    await expect(page.locator("[data-app-path]")).toHaveText(/Chat\s*#design/);
  });

  for (const theme of THEMES)
    test(`unread rooms are loud and read ones quiet, in every room list, at AA (#1623, ${theme})`, async ({ page }) => {
      await prepare(page);
      await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
      await open(page, `/p/${P}/chat/${GENERAL}`);
      // The palette follows the system once the page has read its Look: probe the ink after it settles, not before.
      await settle(page);
      const ink = await page.evaluate(() => {
        const probe = (v: string) => {
          const el = document.body.appendChild(document.createElement("i"));
          el.style.color = `var(${v})`;
          const c = getComputedStyle(el).color;
          el.remove();
          return c;
        };
        return { ink: probe("--ink"), dim: probe("--ink-dim") };
      });
      expect(ink.ink).not.toBe(ink.dim);
      const looks = async (title: Locator) => title.evaluate((el) => ({ weight: Number(getComputedStyle(el).fontWeight), color: getComputedStyle(el).color }));
      const name = (id: string) => page.locator(`.chat-list [data-chat-room="${id}"] .k-row-title`);
      // Unread: full ink and bold; a count where it mentions you, none for plain unread.
      for (const id of ["ch_00000003", "ch_00000004"]) {
        await expect(name(id)).toHaveCSS("color", ink.ink);
        expect((await looks(name(id))).weight).toBeGreaterThanOrEqual(600);
      }
      await expect(page.locator('[data-chat-room="ch_00000003"] .count')).toHaveText("@2");
      await expect(page.locator('[data-chat-room="ch_00000004"] .count')).toHaveCount(0);
      // Read, and muted though unread: dim and regular.
      for (const id of ["ch_00000002", "ch_00000005"]) {
        await expect(name(id)).toHaveCSS("color", ink.dim);
        expect((await looks(name(id))).weight).toBeLessThan(600);
      }
      // The open room is read, but it's where you are: full ink.
      await expect(name(GENERAL)).toHaveCSS("color", ink.ink);
      const contrast = async (sel: string) => (await new AxeBuilder({ page }).include(sel).withRules(["color-contrast"]).analyze()).violations.flatMap((v) => v.nodes.map((n) => n.target.join(" ")));
      expect(await contrast(".chat-list")).toEqual([]);
      // The room switcher (⌘K) by the same rule.
      await page.keyboard.press("ControlOrMeta+k");
      // The switcher focuses its field once it's open: an arrow before that goes elsewhere.
      await expect(page.locator("[data-chat-switcher] input")).toBeFocused();
      // Every room, the arrows off the one read, so it isn't the picked (filled) line.
      const opt = async (name: string) => {
        const li = page.locator("[data-chat-switcher] li").filter({ has: page.locator(".chat-label", { hasText: new RegExp(`^${name}$`) }) });
        await expect(li).toHaveCount(1);
        if (await li.evaluate((el) => el.classList.contains("picked"))) await page.keyboard.press("ArrowDown");
        await expect(li).not.toHaveClass(/picked/);
        return li.locator(".chat-label");
      };
      const launch = await opt("launch");
      await expect(launch).toHaveCSS("color", ink.ink);
      expect((await looks(launch)).weight).toBeGreaterThanOrEqual(600);
      await expect(await opt("noise")).toHaveCSS("color", ink.dim);
      await expect(await opt("design")).toHaveCSS("color", ink.dim);
      expect(await contrast("[data-chat-switcher]")).toEqual([]);
    });

  test("one key, one action (#1535): ⌘K on Chat is the room switcher alone; Ctrl+Shift+K still opens Go to…", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    await page.keyboard.press("ControlOrMeta+k");
    await expect(page.locator("[data-chat-switcher]")).toBeVisible();
    await expect(page.locator("[data-goto]")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-chat-switcher]")).toHaveCount(0);
    await page.keyboard.press("Control+Shift+k");
    await expect(page.locator("[data-goto]")).toBeVisible();
    await expect(page.locator("[data-chat-switcher]")).toHaveCount(0);
  });

  test("Details and a thread are a column of their own, beside the stream", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await page.locator("[data-chat-details]").click();
    const details = await box(page, "[data-chat-details-panel]");
    const stream = await box(page, `[data-room-view="${GENERAL}"]`);
    const side = await box(page, ".chat-side");
    // Rooms, then the stream against them, then a gap and Details.
    expect(Math.round(stream.x)).toBe(Math.round(side.x + side.width));
    expect(details.x).toBeGreaterThan(stream.x + stream.width + 4);
    // The kit's composer: a glow and a round send.
    await expect(page.locator(`[data-room-view="${GENERAL}"] [data-kit="composer"]`)).toBeVisible();

    await page.goto(`/p/${P}/chat/${GENERAL}?thread=1`);
    const thread = page.locator('[data-thread-panel="1"]');
    await expect(thread.locator("[data-msg]")).toHaveCount(2);
    expect((await thread.boundingBox())!.x).toBeGreaterThan(stream.x + 100);
    await expect(thread.locator('[data-kit="composer"]')).toBeVisible();
    await thread.getByRole("textbox", { name: "Reply in thread" }).press("Escape");
    await expect(thread).toHaveCount(0);
    // From nowhere in particular too (#1643).
    await page.goto(`/p/${P}/chat/${GENERAL}?thread=1`);
    await expect(thread.locator("[data-msg]")).toHaveCount(2);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Escape");
    await expect(thread).toHaveCount(0);
    await expect(page).not.toHaveURL(/thread=/);
  });

  test("a thread's reply box takes files as the room's does (#1557): a drop on it or on its replies is outlined, then a chip in the reply, never the room's; a paste too", async ({ page }) => {
    let n = 0;
    await page.route(/\/api\/chat\/rooms\/[^/]+\/files/, (r) => r.fulfill({ json: { id: `fl_${++n}`, name: new URL(r.request().url()).searchParams.get("name"), mime: "image/png", kind: "file", size: 8, url: "/x" } }));
    await open(page, `/p/${P}/chat/${GENERAL}?thread=1`);
    const thread = page.locator('[data-thread-panel="1"]');
    const room = page.locator(`[data-room-view="${GENERAL}"] form.thread-compose`);
    const reply = thread.locator("form.thread-compose");
    await expect(reply).toBeVisible();
    const send = (sel: string, type: string, name: string) =>
      page.locator(sel).first().evaluate(
        (el, { type, name }) => {
          const dt = new DataTransfer();
          dt.items.add(new File([new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10])], name, { type: "image/png" }));
          const e = type === "paste" ? new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }) : new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true });
          el.dispatchEvent(e);
        },
        { type, name },
      );
    const box = '[data-thread-panel="1"] form.thread-compose';
    await send(box, "dragover", "a.png");
    await expect(reply).toHaveClass(/dropping/);
    await send(box, "drop", "a.png");
    await expect(reply).not.toHaveClass(/dropping/);
    await expect(reply.locator('[data-attach-chip="a.png"]')).toBeVisible();
    // On its replies, the reply box takes it too.
    await send('[data-thread-panel="1"] .thread-replies', "drop", "b.png");
    await expect(reply.locator('[data-attach-chip="b.png"]')).toBeVisible();
    await send('[data-thread-panel="1"] textarea', "paste", "c.png");
    await expect(reply.locator('[data-attach-chip="c.png"]')).toBeVisible();
    await expect(room.locator("[data-attach-chip]")).toHaveCount(0);
  });

  test("a draft's staged file is still there when you leave the room and come back, its upload reused, and sending posts it (Arugula #2092)", async ({ page }) => {
    let n = 0;
    await page.route(/\/api\/chat\/rooms\/[^/]+\/files/, (r) => r.fulfill({ json: { id: `fl_${++n}`, name: new URL(r.request().url()).searchParams.get("name"), mime: "image/png", kind: "file", size: 8, url: "/x" } }));
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const box = page.getByRole("textbox", { name: "Message #general" });
    await box.fill("the plan");
    await page.locator(`[data-room-view="${GENERAL}"] [data-attach-input]`).setInputFiles({ name: "plan.png", mimeType: "image/png", buffer: Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]) });
    const chip = page.locator(`[data-room-view="${GENERAL}"] [data-attach-chip="plan.png"]`);
    await expect(chip).toBeVisible();
    await expect(chip).not.toHaveClass(/uploading/);
    // Away to #design, and back.
    await page.locator('[data-chat-room="ch_00000002"]').click();
    await expect(page.locator('[data-room-view="ch_00000002"]')).toBeVisible();
    await expect(page.locator("[data-attach-chip]")).toHaveCount(0);
    await page.locator(`[data-chat-room="${GENERAL}"]`).click();
    await expect(box).toHaveValue("the plan");
    await expect(chip).toBeVisible();
    expect(n).toBe(1);
    await box.press("Enter");
    await expect.poll(() => page.evaluate(() => window.__fx.posted.at(-1))).toMatchObject({ text: "the plan", files: ["fl_1"] });
    await expect(page.locator("[data-attach-chip]")).toHaveCount(0);
    // Sent, it's gone from the draft: back again, no chip.
    await page.locator('[data-chat-room="ch_00000002"]').click();
    await page.locator(`[data-chat-room="${GENERAL}"]`).click();
    await expect(box).toBeVisible();
    await expect(page.locator("[data-attach-chip]")).toHaveCount(0);
  });

  test("cut, undo, redo, paste and select all are the text field's own in the composer, a thread's reply and an edit (Arugula #2044)", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
    await open(page, `/p/${P}/chat/${GENERAL}?thread=1`);
    const edits = async (field: Locator) => {
      await field.fill("");
      await field.pressSequentially("one two");
      for (let i = 0; i < 3; i++) await field.press("Shift+ArrowLeft");
      await field.press("ControlOrMeta+x");
      await expect(field).toHaveValue("one ");
      await field.press("ControlOrMeta+z");
      await expect(field).toHaveValue("one two");
      await field.press("ControlOrMeta+Shift+z");
      await expect(field).toHaveValue("one ");
      await field.press("ControlOrMeta+v");
      await expect(field).toHaveValue("one two");
      await field.press("ControlOrMeta+a");
      await field.press("Backspace");
      await expect(field).toHaveValue("");
    };
    await edits(page.locator(`[data-room-view="${GENERAL}"]`).getByRole("textbox", { name: "Message #general" }));
    await edits(page.locator('[data-thread-panel="1"]').getByRole("textbox", { name: "Reply in thread" }));
    // ↑ in an empty composer edits your last message.
    await page.locator(`[data-room-view="${GENERAL}"]`).getByRole("textbox", { name: "Message #general" }).press("ArrowUp");
    await edits(page.getByRole("textbox", { name: "Edit message" }));
  });

  test("a dialog of Chat's (New direct message) opens over the stream, and a click on it reaches it", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await page.locator('[data-room-new="tm_1/dms"]').click();
    const start = page.locator("[data-dm-start]");
    await expect(start).toBeVisible();
    // Nothing of the stream's column is over it (the rooms' column once clipped its dialogs).
    expect(await start.evaluate((b) => {
      const r = b.getBoundingClientRect();
      const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
      return !!top && (top === b || b.contains(top));
    })).toBe(true);
  });

  test("a call on in a room shows to its readers not on it (Arugula #2216): a 📞 and how many on its row, and under its head who's on it and Join", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const dm = page.locator('[data-chat-room="dm_00000001"]');
    const mark = dm.locator("[data-call-live]");
    await expect(mark).toHaveText("1");
    await expect(mark).toHaveAttribute("aria-label", "On a call: Jake");
    // A room with calls but nobody on one has no mark, nor a strip.
    await expect(page.locator(`[data-chat-room="${GENERAL}"] [data-call-live]`)).toHaveCount(0);
    await expect(page.locator("[data-call-live-bar]")).toHaveCount(0);
    await dm.click();
    const strip = page.locator('[data-room-view="dm_00000001"] [data-call-live-bar="dm_00000001"]');
    await expect(strip).toContainText("On a call");
    await expect(strip.locator("[data-call-live-who]")).toHaveText("Jake");
    const join = strip.locator('[data-call-join="dm_00000001"]');
    await expect(join).toHaveAttribute("aria-keyshortcuts", "p");
    // Join is the 📞's: this page has no calls, so the call bar says why, in
    // the strip's place; closed, the strip is back.
    await join.click();
    const ended = page.locator('[data-call="dm_00000001"][data-call-phase="ended"]');
    await expect(ended).toBeVisible();
    await expect(strip).toHaveCount(0);
    await ended.locator("[data-call-dismiss]").click();
    await expect(strip).toBeVisible();
  });

  test("your presence is behind your picture while chat is on (Arugula #1079)", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    await page.locator("[data-rail] [data-signed-in-as]").click();
    await expect(page.locator(".menu", { hasText: "Your presence" })).toBeVisible();
    await expect(page.getByRole("menuitemradio", { name: "Automatic" })).toHaveAttribute("aria-checked", "true");
    await expect(page.getByRole("menuitemradio", { name: "Appear offline" })).toBeVisible();
  });
});

test("an agent's dot in a DM says what it's doing (Arugula #2185): read when drawn, then on its machine's `agents` events alone, never on a timer: working breathes, then it needs you, then it's idle", async ({ page }) => {
  const DM = "dm_00000001";
  const doing = (state: string) => [{ name: "Release notes", id: "m_jakemac", machine_name: "jake-mac", owner: "acct_b", owner_name: "Jake", hosted: false, state, waiting: 0, lead: false }];
  await page.clock.install();
  await page.addInitScript((agents) => (window.__fxLive = { online: ["m_jakemac"], rooms: { dm_00000001: agents }, reads: [], opened: [] }), doing("working"));
  await open(page, `/p/${P}/chat/${DM}`);
  const reads = () => page.evaluate(() => window.__fxLive!.reads.length);
  // Control says it changed: the room's next read is from after then.
  const changed = async (state: string, at: number) => {
    await page.evaluate((agents) => (window.__fxLive!.rooms.dm_00000001 = agents), doing(state));
    await page.evaluate((at) => window.__fx.live({ type: "agents", machine: "m_jakemac", at }), at);
    await page.clock.runFor(1_100);
  };
  const agent = page.locator(`[data-room-view="${DM}"] [data-msg="2"] .presence-dot`);
  // Its machine is connected first (presence's beat): the dot says it, then what it's doing.
  await page.clock.runFor(15_000);
  await expect(agent).toHaveAttribute("data-agent-state", "working");
  await expect(agent).toHaveAttribute("aria-label", "working");
  await expect(agent).toHaveAttribute("style", /var\(--accent\)/);
  expect(await agent.evaluate((e) => getComputedStyle(e).animationName)).toBe("k-breathe");
  // Jake's own message keeps a person's dot.
  await expect(page.locator(`[data-room-view="${DM}"] [data-msg="1"] [data-agent-state]`)).toHaveCount(0);

  // The stream says which machine's dots it shows, so control tells it of that machine alone.
  await page.evaluate(() => window.__fx.live({ type: "hello", stream: "st_2185" }));
  await expect.poll(() => page.evaluate(() => window.__fxLive!.opened.at(-1)?.agents)).toEqual([{ room: DM, machine: "m_jakemac" }]);
  // No timer: a minute with no event reads nothing, and another machine's change is nothing to it.
  const before = await reads();
  await page.clock.runFor(60_000);
  await page.evaluate(() => window.__fx.live({ type: "agents", machine: "m_other", at: 1 }));
  await page.clock.runFor(1_100);
  expect(await reads()).toBe(before);

  await changed("needs_you", 2185);
  await expect(agent).toHaveAttribute("data-agent-state", "needs_you");
  await expect(agent).toHaveAttribute("aria-label", "needs you");
  await expect(agent).toHaveAttribute("style", /var\(--needs\)/);
  expect(await agent.evaluate((e) => getComputedStyle(e).animationName)).toBe("none");
  expect(await page.evaluate(() => window.__fxLive!.reads.at(-1))).toEqual({ room: DM, since: 2185 });

  await changed("idle", 2186);
  await expect(agent).toHaveAttribute("data-agent-state", "idle");
  await expect(agent).toHaveAttribute("aria-label", "idle");
  await expect(agent).toHaveAttribute("style", /var\(--ink-faint\)/);
  expect(await reads()).toBe(before + 2);
});

test("a thread's strip says what its agent is doing on its machine's `agents` events, not a 15 s poll (Arugula #2286): working, then it needs you, then it's idle; never on a timer (Arugula #2378)", async ({ page }) => {
  const doing = (state: string) => [{ name: "Design lift", id: "m_dust", machine_name: "dust", owner: "acct_a", owner_name: "Sam", hosted: false, state, waiting: 0, lead: true }];
  await page.clock.install();
  await page.addInitScript(
    (agents) => (window.__fxLive = { online: ["m_dust"], rooms: {}, reads: [], opened: [], threads: { "ob_00000001/2": agents }, threadReads: [] }),
    doing("working"),
  );
  await open(page, `/p/${P}/chat/${AGENTS}`);
  await page.locator('[data-thread-footer="2"]').click();
  const strip = page.locator('[data-thread-panel="2"] [data-thread-agents="one"]');
  const reads = () => page.evaluate(() => window.__fxLive!.threadReads!.length);
  // Control says it changed: the strip's next read is from after then.
  const changed = async (state: string, at: number) => {
    await page.evaluate((agents) => (window.__fxLive!.threads!["ob_00000001/2"] = agents), doing(state));
    await page.evaluate((at) => window.__fx.live({ type: "agents", machine: "m_dust", at }), at);
    await page.clock.runFor(1_100);
  };
  await expect(strip.locator(".thread-agent-state")).toHaveText("Working");
  await expect(strip.locator(".thread-agent")).toHaveClass(/\bworking\b/);

  // The stream says which machines the strip shows, so control tells it of them.
  await page.evaluate(() => window.__fx.live({ type: "hello", stream: "st_2286" }));
  await expect.poll(() => page.evaluate(() => window.__fxLive!.opened.at(-1)?.agents)).toContainEqual({ room: AGENTS, machine: "m_dust" });
  // No timer: a minute with no event reads nothing, and another machine's
  // change is nothing to it.
  await page.clock.runFor(1_100);
  const before = await reads();
  await page.clock.runFor(60_000);
  await page.evaluate(() => window.__fx.live({ type: "agents", machine: "m_other", at: 1 }));
  await page.clock.runFor(1_100);
  expect(await reads()).toBe(before);

  await changed("needs_you", 2286);
  await expect(strip.locator(".thread-agent-state")).toHaveText("Needs you");
  expect(await page.evaluate(() => window.__fxLive!.threadReads!.at(-1))).toEqual({ room: AGENTS, parent: 2, since: 2286 });

  await changed("idle", 2287);
  await expect(strip.locator(".thread-agent-state")).toHaveText("Idle");
  expect(await reads()).toBe(before + 2);

  // A reply came in: who waits and how far each read moved.
  await page.evaluate(() => {
    const r = window.__fx.replies["ob_00000001/2"];
    r.push({ ...r[r.length - 1], seq: 10, text: "One more thing." });
    window.__fx.live({ type: "reply", room: "ob_00000001", parent: 2, seq: 10 });
  });
  await expect(page.locator('[data-thread-panel="2"] [data-msg="10"]')).toBeVisible();
  await page.clock.runFor(1_100);
  await expect.poll(reads).toBe(before + 3);

  // A resync may have missed one: it reads again, once.
  await page.evaluate(() => window.__fx.live({ type: "resync" }));
  await page.clock.runFor(1_100);
  await expect.poll(reads).toBe(before + 4);
  await page.clock.runFor(30_000);
  expect(await reads()).toBe(before + 4);
});

test.describe("Agents (Arugula #1522)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the section: the chief of staff, #agents, a channel per open board, closed ones archived; no issue's comments", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const section = page.locator('[data-chat-group="agents"]');
    await expect(section.locator("[data-kit=row] .k-row-title")).toHaveText(["Chief of staff · Arugula", "agents", "Design lift", "A2P", "Product improvements", "Rail and Machines", "archived · 2"]);
    // The chief of staff is here, not under Direct messages.
    await expect(page.locator('[data-chat-group="tm_1/dms"] [data-chat-room="dm_00000003"]')).toHaveCount(0);
    // An issue's comments are listed nowhere.
    await expect(page.locator('[data-chat-room="ob_00000009"]')).toHaveCount(0);
    // A board's lead is its dot.
    await expect(section.locator('[data-agents-board="brd_00000000000000000000000000000001"] [data-board-lead]')).toHaveCount(1);
    await expect(section.locator('[data-agents-board="brd_00000000000000000000000000000003"] [data-board-lead]')).toHaveCount(0);
    // Archived folds.
    await section.locator("[data-agents-archived] > .k-row-line").click();
    await expect(section.locator('[data-agents-board="brd_00000000000000000000000000000005"]')).toBeVisible();
    // It collapses as the others do.
    await section.locator("h2 button").click();
    await expect(section.locator("h2 button")).toHaveAttribute("aria-expanded", "false");
    await expect(section.locator("[data-kit=row]")).toHaveCount(0);
    await section.locator("h2 button").click();
    await expect(section.locator("h2 button")).toHaveAttribute("aria-expanded", "true");
    await expect(section.locator('[data-agents-room]')).toBeVisible();
  });

  test("a starred or moved agents' room is in that one place, not in Agents; unstarred, it is back (Arugula #1753)", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const agents = page.locator('[data-chat-group="agents"]');
    const starred = page.locator('[data-chat-group="starred"]');
    const titles = () => agents.locator("[data-kit=row] .k-row-title");
    await expect(agents.locator("[data-agents-room]")).toBeVisible();
    // Star #agents: it leaves Agents and is under Starred.
    await agents.locator("[data-agents-room] > .k-row-line").click({ button: "right" });
    await page.getByRole("menuitem", { name: "Star", exact: true }).click();
    await expect(agents.locator("[data-agents-room]")).toHaveCount(0);
    await expect(starred.locator(`[data-chat-room="${AGENTS}"] .k-row-title`)).toHaveText("agents");
    await expect(starred.locator(`[data-chat-room="${AGENTS}"] .chat-sigil`)).toHaveText("#");
    // The chief of staff keeps its name and its place in Starred, not in Direct messages.
    await agents.locator("[data-agents-staff] > .k-row-line").click({ button: "right" });
    await page.getByRole("menuitem", { name: "Star", exact: true }).click();
    await expect(starred.locator('[data-chat-room="dm_00000003"] .k-row-title')).toHaveText("Chief of staff · Arugula");
    await expect(agents.locator("[data-agents-staff]")).toHaveCount(0);
    // Its click opens the same place.
    await starred.locator(`[data-chat-room="${AGENTS}"] > .k-row-line`).click();
    await expect(page.locator("[data-app-path]")).toHaveText(/Chat\s*#agents/);
    // A board's channel, made first, moves to a new section.
    const a2p = agents.locator('[data-agents-board="brd_00000000000000000000000000000002"]');
    await a2p.locator("> .k-row-line").click();
    await expect(a2p).toHaveAttribute("data-chat-room", /^ob_/);
    await a2p.locator("> .k-row-line").click({ button: "right" });
    await page.getByRole("menuitem", { name: "New section…" }).click();
    await page.getByRole("textbox", { name: "New section" }).fill("Ops");
    await page.keyboard.press("Enter");
    const ops = page.locator("section[data-chat-group]").filter({ has: page.getByRole("heading", { name: "Ops" }) });
    await expect(ops.locator(".k-row-title")).toHaveText("A2P");
    await expect(agents.locator('[data-agents-board="brd_00000000000000000000000000000002"]')).toHaveCount(0);
    // Unstar: back in Agents, in its usual order.
    await starred.locator(`[data-chat-room="${AGENTS}"] > .k-row-line`).click({ button: "right" });
    await page.getByRole("menuitem", { name: "Remove from Starred" }).click();
    await expect(starred.locator(`[data-chat-room="${AGENTS}"]`)).toHaveCount(0);
    await expect(agents.locator("[data-agents-room]")).toBeVisible();
    await expect(titles().first()).toHaveText("agents");
    // A channel not made yet has no menu to place it by.
    const un = agents.locator("[data-agents-board]:not([data-chat-room])").first();
    await un.locator("> .k-row-line").click({ button: "right" });
    await expect(page.getByRole("menuitem", { name: "Star", exact: true })).toHaveCount(0);
  });

  test("#agents: its name, its About beside it, and a thread in place that Esc leaves", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await page.locator("[data-agents-room] > .k-row-line").click();
    const view = page.locator(`[data-room-view="${AGENTS}"]`);
    await expect(view.locator(".chat-title")).toHaveText("#agents");
    await expect(page.locator("[data-app-path]")).toHaveText(/Chat\s*#agents/);
    await expect(view.getByRole("textbox", { name: "Message #agents" })).toBeVisible();
    const about = page.locator('[data-agents-about="agents"]');
    await expect(about).toContainText("Chief of staff");
    await expect(about.locator("[data-reach-rules]")).toContainText("every lead, no tag needed");
    await expect(view.locator("[data-chat-details]")).toHaveCount(0);
    // A thread opens in the room's own column, the About still beside it.
    await view.locator('[data-thread-footer="2"]').click();
    const thread = page.locator('[data-thread-panel="2"][data-thread-in-place]');
    await expect(thread).toBeVisible();
    await expect(view).toHaveCount(0);
    await expect(about).toBeVisible();
    await expect(thread.locator("[data-thread-back]")).toHaveText("#agents");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Escape");
    await expect(thread).toHaveCount(0);
    await expect(view).toBeVisible();
  });

  for (const width of [1440, 1100])
    test(`Who a post reaches is a row a rule, none over another, at ${width} wide (Arugula #1564)`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      for (const room of [AGENTS, "ob_00000002"]) {
        await open(page, `/p/${P}/chat/${room}`);
        const reach = page.locator("[data-reach-rules]");
        await expect(reach).toBeVisible();
        const list = (await reach.boundingBox())!;
        const rows = await reach.locator("> div").evaluateAll((els) =>
          els.map((el) => {
            const r = el.getBoundingClientRect();
            const [dt, dd] = [el.querySelector("dt")!, el.querySelector("dd")!].map((x) => x.getBoundingClientRect());
            return { top: r.top, bottom: r.bottom, left: r.left, width: r.width, dtRight: dt.right, ddLeft: dd.left, inside: dt.bottom <= r.bottom + 0.5 && dd.bottom <= r.bottom + 0.5 };
          }),
        );
        expect(rows.length).toBeGreaterThan(3);
        for (const [i, r] of rows.entries()) {
          // Each row spans the list, its words beside its reach, inside it.
          expect(Math.abs(r.width - list.width)).toBeLessThan(1);
          expect(r.dtRight).toBeLessThanOrEqual(r.ddLeft);
          expect(r.inside).toBe(true);
          if (i) expect(r.top).toBeGreaterThanOrEqual(rows[i - 1]!.bottom - 0.5);
        }
        // A long name is cut short; its tooltip has it whole.
        for (const name of await page.locator(".chat-about-name").all()) expect(await name.getAttribute("title")).toBe(await name.textContent());
      }
    });

  test("a board's channel is made on its first click, and opens on the board", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const a2p = page.locator('[data-agents-board="brd_00000000000000000000000000000002"]');
    await expect(a2p).not.toHaveAttribute("data-chat-room");
    await a2p.locator("> .k-row-line").click();
    await expect(page.locator("[data-app-path]")).toHaveText(/Chat\s*#A2P/);
    await expect(a2p).toHaveAttribute("data-chat-room", /^ob_/);
    await expect(page.locator("[data-agents-open-board]")).toHaveAttribute("href", /\/boards?\/brd_00000000000000000000000000000002|A2P/);
  });

  test("j and k move through the agents' rooms; g a is #agents", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    await page.locator("[data-app-path]").click();
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    await expect(page.getByRole("textbox", { name: "Message #agents" })).toBeFocused();
    // Never from the box you write in.
    await page.keyboard.press("j");
    await expect(page.locator("[data-app-path]")).toHaveText(/#agents/);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("j");
    await expect(page.locator("[data-app-path]")).toHaveText(/#Design lift/);
    // A room opened by a key leaves the keys with the page.
    await expect(page.getByRole("textbox", { name: "Message #Design lift" })).not.toBeFocused();
    await page.keyboard.press("k");
    await expect(page.locator("[data-app-path]")).toHaveText(/#agents/);
    await page.keyboard.press("k");
    await expect(page.locator("[data-app-path]")).toHaveText(/Chief of staff/);
    // Its room's sigil is the chief of staff's ✦ (#1617).
    await expect(page.locator('[data-room-view="dm_00000003"] .chat-title-sigil')).toHaveText("✦");
  });
});

test.describe("Tags (Arugula #1522)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("@ in #agents lists channel, here, cos and each board's lead, with the rule; a pick goes by id and draws as a pill with its receipt", async ({ page }) => {
    await open(page, `/p/${P}/chat/${AGENTS}`);
    const view = page.locator(`[data-room-view="${AGENTS}"]`);
    // Tags already said: pills, and who each post reached.
    await expect(view.locator('[data-msg="2"] [data-tag="board"]')).toHaveText(["@Design lift", "@A2P"]);
    // Who each went to (#1560): one icon after the time, in its worst state's tone, and a hover's card.
    const icon = view.locator('[data-msg="2"] .thread-head .receipt-icon');
    await expect(icon).toHaveAttribute("data-receipt", "2");
    await expect(icon).toHaveAttribute("data-tone", "warn");
    await icon.hover();
    const card = view.locator('[data-msg="2"] [data-receipt-card]');
    await expect(card.locator(".mention-line")).toHaveText(["Design lift lead read", "A2P lead waiting: no session took it"]);
    await expect(card).not.toBeFocused();
    await page.mouse.move(0, 0);
    await expect(card).toHaveCount(0);
    await expect(view.locator('[data-msg="4"] .receipt-icon')).toHaveCount(0);
    await expect(view.locator("[data-reached], .chat-reached")).toHaveCount(0);
    await view.locator('[data-msg="5"] .receipt-icon').click();
    await expect(view.locator('[data-msg="5"] [data-receipt-card] .mention-line')).toHaveCount(3);
    await expect(view.locator('[data-msg="5"] [data-receipt-card] button.mention-link')).toHaveText("answered ↗");
    // The composer says who a post here reaches.
    await expect(view.locator(".k-composer-to")).toHaveText("Every lead gets this, no tag needed");
    const box = view.getByRole("textbox", { name: "Message #agents" });
    await box.fill("Deploying web at 12:30. @");
    const list = page.locator("[data-tag-list=agents]");
    await expect(list.locator("[data-tag-option]")).toHaveCount(7);
    await expect(list.locator("[data-tag-option] b").first()).toHaveText("@channel");
    await expect(list.locator("[data-tag-rule]")).toContainText("A lead's post reaches only the leads it tags.");
    await box.press("A");
    await box.press("2");
    await expect(list.locator("[data-tag-option]")).toHaveCount(1);
    await box.press("Enter");
    await expect(box).toHaveValue("Deploying web at 12:30. @A2P ");
    await box.press("Enter");
    await expect.poll(() => page.evaluate(() => window.__fx.posted.at(-1))).toEqual({ text: "Deploying web at 12:30. @A2P ", tags: [{ kind: "board", board: "brd_00000000000000000000000000000002", text: "A2P" }] });
    const sent = view.locator('[data-msg="7"]');
    await expect(sent.locator('[data-tag="board"]')).toHaveText("@A2P");
    await expect(sent.locator(".receipt-icon")).toHaveAttribute("data-receipt", "2");
    // No "nobody called" for a tag's first word.
    await box.fill("@Design lift, rebase please");
    await box.press("Escape");
    await box.press("Enter");
    await expect(view.locator('[data-msg="8"]')).toBeVisible();
    await expect(page.getByText(/Nobody here called/)).toHaveCount(0);
  });

  test("a board channel's post shows its lead when it names the lead or once the lead has read it, not for leading the channel (#1560, Arugula #1739, #1877)", async ({ page }) => {
    await open(page, `/p/${P}/chat/ob_00000002`);
    const card = (seq: number) => page.locator(`[data-msg="${seq}"] [data-receipt-card] .mention-line`);
    const icon = page.locator('[data-msg="1"] .receipt-icon');
    await expect(icon).toHaveAttribute("data-tone", "quiet");
    await icon.click();
    await expect(card(1)).toHaveText(["Design lift lead read"]);
    await page.keyboard.press("Escape");
    // The lead's own post went to nobody else: no icon.
    await expect(page.locator('[data-msg="2"] .receipt-icon')).toHaveCount(0);
    // A plain post on its way to the lead, which got it by leading the channel: no icon (Arugula #1739).
    await expect(page.locator('[data-msg="3"] .receipt-icon')).toHaveCount(0);
    // Once the lead has read one, its receipt says so (Arugula #1877).
    const read = page.locator('[data-msg="5"] .receipt-icon');
    await expect(read).toHaveAttribute("data-tone", "quiet");
    await expect(read).toHaveAttribute("data-receipt", "1");
    await read.click();
    await expect(card(5)).toHaveText(["Design lift lead read"]);
    await page.keyboard.press("Escape");
    // Working is a dim pulse, not the accent: geek's, alone.
    const working = page.locator('[data-msg="4"] .receipt-icon');
    await expect(working).toHaveAttribute("data-tone", "pending");
    await expect(working).toHaveAttribute("data-receipt", "1");
    await working.click();
    await expect(card(4)).toHaveText(["lab working…"]);
  });

  test("a failed turn's sign-out line (Arugula #2365): Sign in on its machine opens a new shell there with the sign-in typed in, only where the page opens shells on that machine, and its chip doesn't say asleep", async ({ page }) => {
    const text = "Chief of staff (Arugula) couldn't answer: Claude Code on dust is signed out. Sign in again: run `claude auth login` in a terminal on dust. Every Claude agent on dust shares this sign-in.";
    const pane = { machine: "m_dust", machine_name: "dust", pane: "59", opens: true };
    await page.addInitScript(
      ({ text, pane }) => {
        const agent = { machine: "m_dust", machine_name: "dust", session: "Chief of staff · prj_aaaa0002" };
        window.__fxMore = { dm_00000003: [{ seq: 12, name: "Chief of staff", text, more: { agent, pane } }, { seq: 13, name: "Chief of staff", text: "Done: the cut is green.", more: { agent, pane } }] };
        window.__fxShells = { machines: [{ machine: "m_dust", name: "dust" }], started: [], opened: [] };
      },
      { text, pane },
    );
    await open(page, `/p/${P}/chat/dm_00000003`);
    const line = page.locator('[data-room-view="dm_00000003"] [data-msg="12"]');
    await expect(line).toContainText("Claude Code on dust is signed out");
    // Its pane's machine isn't up to this page: still not "asleep" beside a failure.
    await expect(line.locator(".chat-pane-asleep")).toHaveCount(0);
    // Another post of the agent's about its pane: no sign-in.
    await expect(page.locator('[data-room-view="dm_00000003"] [data-msg="13"] [data-sign-in]')).toHaveCount(0);
    const signIn = line.getByRole("button", { name: "Sign in on dust" });
    await expect(signIn).toBeVisible();
    // Nothing opened until the click.
    expect(await page.evaluate(() => window.__fxShells!.started)).toEqual([]);
    await signIn.click();
    await expect.poll(() => page.evaluate(() => window.__fxShells!.opened)).toEqual([{ machine: "m_dust", pane: "60" }]);
    expect(await page.evaluate(() => window.__fxShells!.started)).toEqual([{ machine: "m_dust", typed: "claude auth login" }]);
  });

  test("a sign-out line on a machine the page opens no shells on (Arugula #2365) has no Sign in: its words say what to run", async ({ page }) => {
    await page.addInitScript(() => {
      const agent = { machine: "m_dust", machine_name: "dust", session: "Chief of staff · prj_aaaa0002" };
      const text = "Chief of staff (Arugula) couldn't answer: Claude Code on dust is signed out. Sign in again: run `claude auth login` in a terminal on dust. Every Claude agent on dust shares this sign-in.";
      window.__fxMore = { dm_00000003: [{ seq: 12, name: "Chief of staff", text, more: { agent, pane: { machine: "m_dust", machine_name: "dust", pane: "59", opens: true } } }] };
      // Shells only on another machine of the reader's.
      window.__fxShells = { machines: [{ machine: "m_geek", name: "geek" }], started: [], opened: [] };
    });
    await open(page, `/p/${P}/chat/dm_00000003`);
    const line = page.locator('[data-room-view="dm_00000003"] [data-msg="12"]');
    await expect(line).toContainText("run claude auth login in a terminal on dust");
    await expect(line.locator("[data-sign-in]")).toHaveCount(0);
  });

  test("a staff room's or an issue thread's plain post shows the lead the room tells once it has read or answered it, or didn't get it, not on its way; a mention always (Arugula #1751, #1877)", async ({ page }) => {
    await open(page, `/p/${P}/chat/dm_00000003`);
    const staff = page.locator('[data-room-view="dm_00000003"]');
    const card = (room: Locator, seq: number) => room.locator(`[data-msg="${seq}"] [data-receipt-card] .mention-line`);
    await expect(staff.locator('[data-msg="1"]')).toBeVisible();
    // Working: on its way, no icon.
    await expect(staff.locator('[data-msg="1"] .receipt-icon')).toHaveCount(0);
    await expect(staff.locator('[data-msg="2"] .receipt-icon')).toHaveAttribute("data-receipt", "1");
    for (const [seq, tone, words] of [
      [3, "quiet", /read$/],
      [9, "quiet", /answered ↗$/],
      [11, "warn", /offline or didn't answer$/],
    ] as const) {
      const icon = staff.locator(`[data-msg="${seq}"] .receipt-icon`);
      await expect(icon).toHaveAttribute("data-tone", tone);
      await expect(icon).toHaveAttribute("data-receipt", "1");
      await icon.click();
      await expect(card(staff, seq)).toHaveText([words]);
      await page.keyboard.press("Escape");
    }
    await page.goto(`/p/${P}/chat/ob_00000009`);
    const issue = page.locator('[data-room-view="ob_00000009"]');
    await expect(issue.locator('[data-msg="1"]')).toBeVisible();
    // A plain post on its way to the thread's lead, and the lead's own read by its starter: no icon.
    await expect(issue.locator('[data-msg="1"] .receipt-icon')).toHaveCount(0);
    await expect(issue.locator('[data-msg="2"] .receipt-icon')).toHaveCount(0);
    await expect(issue.locator('[data-msg="3"] .receipt-icon')).toHaveAttribute("data-receipt", "1");
    // Answered: the lead's row links its reply.
    const answered = issue.locator('[data-msg="4"] .receipt-icon');
    await expect(answered).toHaveAttribute("data-tone", "quiet");
    await answered.click();
    await expect(card(issue, 4)).toHaveText([/answered ↗$/]);
    await expect(card(issue, 4).locator(".mention-link")).toHaveAttribute("title", "Reply 5");
  });

  test("Arugula's own post is Arugula's, with its mark, and its ask's card shows no raw age (Arugula #2049)", async ({ page }, info) => {
    await open(page, `/p/${P}/chat/dm_00000003`);
    const post = page.locator('[data-room-view="dm_00000003"] [data-msg="5"]');
    await expect(post).toBeVisible();
    // Arugula, its mark and no "via": never a deleted account's letters.
    await expect(post.locator(".thread-name")).toHaveText("Arugula");
    await expect(post.locator("[data-arugula-avatar] svg.mark")).toBeVisible();
    await expect(post.locator("[data-via]")).toHaveCount(0);
    await expect(post).not.toContainText("deleted account");
    // The withdrawn ask's receipt: who and why, but no age since 1970.
    const card = post.locator('[data-link-card-ask="ask_cleared"][data-ask-state="withdrawn"]');
    await expect(card).toContainText("the issue closed");
    await expect(card).not.toContainText(/\d{3,}d\b/);
    await post.screenshot({ path: info.outputPath("arugula-post.png") });
  });

  test("the chief of staff's log line is a small centered line under its name, its real message after it a message; a system line's link is a link (Arugula #2091)", async ({ page }, info) => {
    await open(page, `/p/${P}/chat/dm_00000003`);
    const view = page.locator('[data-room-view="dm_00000003"]');
    const line = view.locator('[data-msg="6"]');
    await expect(line).toHaveClass("msg-system");
    await expect(line).toHaveAttribute("data-log-line", "");
    await expect(line.locator("b")).toHaveText("Chief of staff:");
    await expect(line).toContainText('Done alone (1 of 50 today): closed %12 "lint", an agent your card started');
    await expect(line.locator("time")).toBeVisible();
    await expect(line.locator(".msg-avatar, .thread-name")).toHaveCount(0);
    const css = await line.evaluate((el) => ({ align: getComputedStyle(el).textAlign, size: parseFloat(getComputedStyle(el).fontSize) }));
    const body = await view.locator('[data-msg="7"] .thread-text, [data-msg="7"] p').first().evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
    expect(css.align).toBe("center");
    expect(css.size).toBeLessThan(body);
    // The real message after it starts its own run: its face and name.
    const real = view.locator('[data-msg="7"]');
    await expect(real).toHaveClass(/first/);
    await expect(real.locator(".msg-avatar.is-chief")).toBeVisible();
    // The platform's line: its link a link, not raw Markdown.
    const platform = view.locator('[data-msg="8"]');
    await expect(platform.locator('a[href="/issues/iss_108"]')).toHaveText("#108");
    await expect(platform).not.toContainText("](");
    await expect(platform.locator("b")).toHaveCount(0);
    await view.locator('[data-msg="6"]').scrollIntoViewIfNeeded();
    await view.screenshot({ path: info.outputPath("cos-log-line.png") });
  });

  test("a thread agent's read mark is a row in its reply's receipt, not a pill of its own (#1560)", async ({ page }) => {
    await open(page, `/p/${P}/chat/${AGENTS}`);
    await page.locator('[data-thread-footer="2"]').click();
    const thread = page.locator('[data-thread-panel="2"]');
    const icon = thread.locator('[data-msg="9"] .receipt-icon');
    await expect(icon).toHaveAttribute("data-tone", "quiet");
    await icon.click();
    await expect(thread.locator('[data-msg="9"] [data-receipt-card] .mention-line')).toHaveText(["Design lift lead read"]);
    await expect(page.locator("[data-thread-seen], .thread-seen")).toHaveCount(0);
    // Design lift wrote 7: nothing read it there.
    await expect(thread.locator('[data-msg="7"] .receipt-icon')).toHaveCount(0);
    // The To row reads a chief of staff by its role, never its project's id (#1561), and still sends its name.
    await expect(thread.locator("[data-thread-to-agent]")).toHaveText(["Design lift lead", "Chief of staff · lead"]);
    await expect(thread.locator("[data-thread-to]")).not.toContainText("prj_");
  });

  test("a board's channel says its lead gets a post; another room's @ lists only its projects' boards (#1582)", async ({ page }) => {
    await open(page, `/p/${P}/chat/ob_00000003`);
    await expect(page.locator('[data-room-view="ob_00000003"] .k-composer-to')).toHaveText("Its lead gets this · @here adds active workers");
    await page.goto(`/p/${P}/chat/${GENERAL}`);
    const box = page.getByRole("textbox", { name: "Message #general" });
    await box.fill("@");
    await expect(page.locator("[data-tag-list]")).toHaveCount(0);
    await expect(page.locator("[data-tag-option] b")).toHaveText(["@cos", "@Design lift", "@A2P", "@Product improvements", "@Rail and Machines"]);
    await expect(page.locator('[data-tag-option="here"]')).toHaveCount(0);
  });
});

test.describe("Board tags everywhere, agents by what they are (Arugula #1582)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("@Design lift in a team channel: picked from the list, sent by id, drawn as a tag, and its receipt is the lead", async ({ page }) => {
    await open(page, `/p/${P}/chat/ch_00000002`);
    const view = page.locator('[data-room-view="ch_00000002"]');
    const box = view.getByRole("textbox", { name: "Message #design" });
    await box.fill("Ready for review @des");
    await expect(page.locator("[data-tag-option]")).toHaveCount(1);
    await expect(page.locator('[data-tag-option="board"] span').last()).toHaveText("its lead");
    await box.press("Enter");
    await expect(box).toHaveValue("Ready for review @Design lift ");
    await box.press("Enter");
    await expect.poll(() => page.evaluate(() => window.__fx.posted.at(-1))).toEqual({ text: "Ready for review @Design lift ", tags: [{ kind: "board", board: "brd_00000000000000000000000000000001", text: "Design lift" }] });
    const sent = view.locator('[data-msg="4"]');
    await expect(sent.locator('[data-tag="board"]')).toHaveText("@Design lift");
    await sent.locator(".receipt-icon").click();
    await expect(sent.locator("[data-receipt-card] .mention-line")).toHaveText(["Design lift lead read"]);
    await expect(page.getByText(/Nobody here called/)).toHaveCount(0);
  });

  test("an agent's post in a team channel: its @Design lift, read by control from its text, draws as the board's tag", async ({ page }) => {
    await open(page, `/p/${P}/chat/ch_00000002`);
    const post = page.locator('[data-room-view="ch_00000002"] [data-msg="1"]');
    await expect(post.locator('[data-tag="board"]')).toHaveText("@Design lift");
    await expect(post.locator(".receipt-icon")).toHaveAttribute("data-receipt", "1");
  });

  test("no author line says machine/…: a lead by its board, the chief of staff by its role, others by their session; a hover shows the machine", async ({ page }) => {
    for (const [room, names] of [
      [AGENTS, ["Chief of staff", "Launch: engineering", "Onboarding", "Rail and Machines", "Chief of staff"]],
      ["ob_00000002", ["Design lift lead"]],
      ["ch_00000002", ["ux pass", "Design lift lead"]],
    ] as const) {
      await page.goto("about:blank");
      await open(page, `/p/${P}/chat/${room}`);
      const authors = page.locator(`[data-room-view="${room}"] .chat-agent-name`);
      await expect(authors).toHaveText([...names]);
      for (const t of await authors.allTextContents()) expect(t).not.toContain("/");
      await expect(authors.first()).toHaveAttribute("title", /on dust · dust\//);
      await expect(authors.first()).toHaveAttribute("data-agent-name", /^dust\//);
    }
  });

  // Arugula #1715: an agent's role is its face, its person's picture the
  // corner; any other agent is ✻, never its person's picture (#2019).
  test("a lead's face is ✻ on its board's color, the chief of staff's ✦, any other agent's ✻, each with its person's picture in the corner", async ({ page }) => {
    await open(page, `/p/${P}/chat/ob_00000002`);
    const lead = page.locator('[data-room-view="ob_00000002"] .avatar-wrap.by-agent').first();
    await expect(lead).toHaveAttribute("data-agent-face", "✻");
    await expect(lead.locator(".msg-avatar")).toHaveAttribute("style", /--id: var\(--joy-\d\)/);
    await expect(lead.locator("[data-agent-mark]")).toHaveAttribute("data-agent-person", /./);
    // The About's lead row wears the same board color.
    const color = await lead.locator(".msg-avatar").getAttribute("style");
    await expect(page.locator('.chat-about-who .k-avatar[aria-label="Design lift"]')).toHaveAttribute("style", color!);
    await page.goto("about:blank");
    await open(page, `/p/${P}/chat/${AGENTS}`);
    const faces = page.locator(`[data-room-view="${AGENTS}"] .avatar-wrap.by-agent`);
    await expect(faces.first()).toHaveAttribute("data-agent-face", "✦");
    await expect(faces.first().locator("[data-agent-mark]")).toHaveAttribute("data-agent-person", /./);
    await expect(page.locator('.chat-about-who .k-avatar[aria-label="Chief of staff"]')).toHaveText("✦");
    await expect(faces.nth(1)).toHaveAttribute("data-agent-face", "✻");
    await expect(faces.nth(1).locator(".msg-avatar")).toHaveText("✻");
    await expect(faces.nth(1).locator(".msg-avatar img")).toHaveCount(0);
    await expect(faces.nth(1).locator("[data-agent-mark]")).toHaveAttribute("data-agent-person", /./);
  });

  // Arugula #2019: a thread's faces draw an agent's reply under its mark, apart
  // from its person's own, in light and dark.
  for (const scheme of THEMES) {
    test(`a thread's repliers: an agent under its mark, its person under their picture (${scheme})`, async ({ page }) => {
      await prepare(page);
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await open(page, `/p/${P}/chat/${AGENTS}`);
      await settle(page);
      const faces = page.locator(`[data-room-view="${AGENTS}"] [data-thread-footer="2"] .thread-footer-faces > *`);
      await expect(faces).toHaveCount(3);
      // The newest first on the wire, drawn oldest first: the chief, Sam, Sam's issue agent.
      await expect(faces.nth(0)).toHaveAttribute("data-agent-face", "✦");
      await expect(faces.nth(1)).not.toHaveClass(/by-agent/);
      await expect(faces.nth(2)).toHaveAttribute("data-agent-face", "✻");
      await expect(faces.nth(2).locator(".msg-avatar img")).toHaveCount(0);
      await page.locator(`[data-room-view="${AGENTS}"] [data-msg="2"]`).screenshot({ path: test.info().outputPath(`thread-faces-${scheme}.png`) });
    });
  }

  // Arugula #1569: a person starts a thread in #agents and a board's channel
  // from a message's hover tools, as in any channel.
  async function startThread(page: Page, id: string, seq: number) {
    const view = page.locator(`[data-room-view="${id}"]`);
    await view.locator(`[data-msg="${seq}"]`).hover();
    await view.locator(`[data-msg="${seq}"] [data-msg-thread]`).click();
    const thread = page.locator(`[data-thread-panel="${seq}"][data-thread-in-place]`);
    const box = thread.getByRole("textbox", { name: "Reply in thread" });
    await box.fill("On it.");
    await box.press("Enter");
    await expect.poll(() => page.evaluate(() => window.__fx.posted.at(-1))).toMatchObject({ text: "On it.", parent: seq });
    await expect(thread.getByText("On it.")).toBeVisible();
    await thread.locator("[data-thread-back]").click();
    await expect(view.locator(`[data-thread-footer="${seq}"]`)).toContainText("1 reply");
  }

  test("#agents and a board's channel: a message's hover tools start a thread, and its reply counts under it", async ({ page }) => {
    await open(page, `/p/${P}/chat/${AGENTS}`);
    await expect(page.locator(`[data-room-view="${AGENTS}"] [data-thread-footer="4"]`)).toHaveCount(0);
    await startThread(page, AGENTS, 4);
    const board = "ob_00000003";
    await page.goto(`/p/${P}/chat/${board}`);
    const box = page.locator(`[data-room-view="${board}"]`).getByRole("textbox", { name: "Message #Product improvements" });
    await box.fill("Who takes the copy pass?");
    await box.press("Enter");
    await startThread(page, board, 1);
  });
});

test.describe("A room as a pane (Arugula #1522)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  const PI = "brd_00000000000000000000000000000003";
  const posted = (page: Page) => page.evaluate(() => window.__fx.layoutsPosted);

  test("a board's + pane offers #agents and its channel; #agents opens beside the board as Chat's room", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await page.locator("[data-place-add]").click();
    await expect(page.locator('[data-add-pane-sheet] [data-open-anything-row="board:channel"]')).toContainText(/#Product improvements/);
    await page.locator(`[data-add-pane-sheet] [data-open-anything-row="${AGENTS}"] .k-row-line`).click();
    await expect.poll(() => posted(page)).toEqual([{ place: `board:${PI}`, change: { op: "show", pane: { kind: "room", ref: AGENTS, title: "#agents", machine: null, state: null }, intent: "beside", tab: "home", in_place_of: null, beside: "lanes", edge: "right" } }]);
    const pane = page.locator(`[data-pane-kind="room"] [data-room-pane="${AGENTS}"]`);
    await expect(pane.locator(`[data-room-view="${AGENTS}"] [data-msg]`)).toHaveCount(6);
    await expect(pane.getByRole("textbox", { name: "Message #agents" })).toBeAttached();
    // The pane is the room alone: no rooms list.
    await expect(pane.locator(".chat-side")).toHaveCount(0);
  });

  test("Open anything's rooms are Chat's: unread bold with its count, read dim (#1623)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await page.locator("[data-place-add]").click();
    const row = (id: string) => page.locator(`[data-add-pane-sheet] [data-open-anything-row="${id}"]`);
    await expect(row(AGENTS)).toHaveAttribute("data-bold", "true");
    await expect(row(AGENTS).locator(".count")).toHaveText("1");
    await page.locator("[data-add-pane-sheet] [data-open-anything] input").fill("#design");
    await expect(row("ch_00000002")).toHaveAttribute("data-read", "");
    await expect(row("ch_00000002")).not.toHaveAttribute("data-bold");
    await expect(row("ch_00000002").locator(".count")).toHaveCount(0);
  });

  test("g a from any page goes to #agents (#1534)", async ({ page }) => {
    await open(page, `/p/${P}/docs`);
    await expect(page.locator("main h1")).toHaveText("Docs");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    await expect(page.locator(`[data-room-view="${AGENTS}"]`)).toBeVisible();
  });

  test("g a on a board opens #agents beside it", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    await expect(page.locator(`[data-room-pane="${AGENTS}"]`)).toBeVisible();
  });

  test("a room beside the board fills its pane: its composer at the pane's bottom (#1603)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    const pane = page.locator('[data-pane-kind="room"]');
    const composer = pane.locator('[data-kit="composer"]', { has: page.getByRole("textbox", { name: "Message #agents" }) });
    await expect(composer).toBeVisible();
    await expect
      .poll(async () => {
        const [p, c] = [await pane.boundingBox(), await composer.boundingBox()];
        return p && c ? p.y + p.height - (c.y + c.height) : -1;
      })
      .toBeLessThanOrEqual(16);
    expect((await pane.boundingBox())!.height).toBeGreaterThan(600);
  });

  test("a room pane's thread opens in the pane, with ‹ #room back, not on Chat's page (#1603)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    const pane = page.locator('[data-pane-kind="room"]');
    const view = pane.locator(`[data-room-view="${AGENTS}"]`);
    // A thread started from a message's hover tools opens here.
    await view.locator('[data-msg="4"]').hover();
    await view.locator('[data-msg="4"] [data-msg-thread]').click();
    const thread = pane.locator('[data-thread-panel="4"]');
    const box = thread.getByRole("textbox", { name: "Reply in thread" });
    await box.fill("On it.");
    await box.press("Enter");
    await expect(thread.getByText("On it.")).toBeVisible();
    await thread.locator("[data-thread-back]").click();
    // Its reply count opens it here again; the page stays the board's.
    await view.locator('[data-thread-footer="4"]').click();
    await expect(thread).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/boards/${PI}`));
    await expect(thread.locator("[data-thread-back]")).toHaveAccessibleName("Back to #agents");
    await thread.locator("[data-thread-back]").click();
    await expect(view).toBeVisible();
    await expect(view.getByRole("textbox", { name: "Message #agents" })).toBeVisible();
  });

  test("Esc in a pane's thread goes back to its room, in that pane; the page and the board stay (#1643)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await page.locator("[data-place-add]").click();
    await page.locator("[data-add-pane-sheet] [data-open-anything] input").fill("#general");
    await page.locator(`[data-add-pane-sheet] [data-open-anything-row="${GENERAL}"] .k-row-line`).click();
    const pane = page.locator('[data-pane-kind="room"]');
    const view = pane.locator(`[data-room-view="${GENERAL}"]`);
    const thread = pane.locator('[data-thread-panel="1"]');
    const url = page.url();
    const shown = await posted(page);
    for (const from of ["nowhere", "the thread"] as const) {
      await view.locator('[data-thread-footer="1"]').click();
      await expect(thread).toBeVisible();
      if (from === "nowhere") await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      else await thread.locator('[data-msg="4"]').click();
      await page.keyboard.press("Escape");
      await expect(thread).toHaveCount(0);
      await expect(view.locator('[data-msg="1"]')).toBeVisible();
      // Not a step back on the page: the board, its lanes and the pane stay.
      expect(page.url()).toBe(url);
      await expect(page.locator('[data-place-pane="lanes"]')).toBeVisible();
      expect(await posted(page)).toEqual(shown);
    }
    // A menu in the pane takes Esc first; the thread stays.
    await view.locator('[data-thread-footer="1"]').click();
    await thread.locator('[data-msg="4"]').hover();
    await thread.locator('[data-msg="4"] [data-msg-more]').click();
    await expect(page.getByRole("menu")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(thread).toBeVisible();
    // In the reply box: an open @ list takes the first Esc; the next closes
    // the thread, its draft kept for when it opens again.
    const reply = thread.getByRole("textbox", { name: "Reply in thread" });
    await reply.click();
    await reply.pressSequentially("Half a reply @");
    await expect(thread.locator(".mention-pick")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(thread.locator(".mention-pick")).toHaveCount(0);
    await expect(thread).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(thread).toHaveCount(0);
    // The keys are the pane's room's list, not the page's body: `g a` works next.
    await expect
      .poll(() => page.evaluate((id) => !!document.activeElement?.closest(`[data-pane-kind="room"] [data-room-view="${id}"] .thread-list`), GENERAL))
      .toBe(true);
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    await expect(page.locator(`[data-room-pane="${AGENTS}"]`)).toBeVisible();
    await view.locator('[data-thread-footer="1"]').click();
    await expect(reply).toHaveValue("Half a reply @");
  });

  test("Esc is the focused pane's: with the board's lanes focused, a pane's thread stays (#1643)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    const pane = page.locator('[data-pane-kind="room"]');
    await pane.locator(`[data-room-view="${AGENTS}"] [data-thread-footer="2"]`).click();
    const thread = pane.locator('[data-thread-panel="2"]');
    await expect(thread).toBeVisible();
    // The board's own pane, focused.
    const lanes = page.locator('[data-place-pane="lanes"]');
    await lanes.dispatchEvent("pointerdown");
    await expect(lanes).toHaveAttribute("data-pane-focused", "");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Escape");
    await expect(thread).toBeVisible();
  });

  test("a file dropped on a pane's thread, or its room, goes to that one's composer, and the sidebar's to its own (#1645)", async ({ page }) => {
    let n = 0;
    await page.route(/\/api\/chat\/rooms\/[^/]+\/files/, (r) => r.fulfill({ json: { id: `fl_${++n}`, name: new URL(r.request().url()).searchParams.get("name"), mime: "image/png", kind: "file", size: 8, url: "/x" } }));
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    const side = page.locator(".board-desk-side");
    const sideBox = side.locator("form, [data-kit=composer]").filter({ has: page.getByRole("textbox", { name: "Message the board's thread" }) }).last();
    await expect(sideBox).toBeVisible();
    await page.locator("[data-place-add]").click();
    await page.locator("[data-add-pane-sheet] [data-open-anything] input").fill("#general");
    await page.locator(`[data-add-pane-sheet] [data-open-anything-row="${GENERAL}"] .k-row-line`).click();
    const pane = page.locator('[data-pane-kind="room"]');
    const view = pane.locator(`[data-room-view="${GENERAL}"]`);
    /** A file dragged over `target` and dropped on it, as a desktop's drag does. */
    const drop = (target: Locator, name: string) =>
      target.evaluate((el, name) => {
        const dt = new DataTransfer();
        dt.items.add(new File([new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10])], name, { type: "image/png" }));
        for (const type of ["dragenter", "dragover", "drop"]) el.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true }));
      }, name);
    const chips = (where: Locator) => where.locator("[data-attach-chip]");
    // The pane's thread: on its replies, into its reply box.
    await view.locator('[data-thread-footer="1"]').click();
    const thread = pane.locator('[data-thread-panel="1"]');
    const replyBox = thread.locator('[data-kit="composer"]');
    await expect(replyBox).toBeVisible();
    await drop(thread.locator(".thread-replies"), "thread.png");
    await expect(chips(replyBox)).toHaveText(/thread\.png/);
    await expect(chips(sideBox)).toHaveCount(0);
    // The pane's room, no thread open: into the room's composer.
    await thread.locator("[data-thread-back]").click();
    const roomBox = view.locator("form, [data-kit=composer]").filter({ has: page.getByRole("textbox", { name: "Message #general" }) }).last();
    await expect(roomBox).toBeVisible();
    await drop(view.locator(`[data-room="${GENERAL}"]`), "room.png");
    await expect(chips(roomBox)).toHaveText(/room\.png/);
    await expect(chips(sideBox)).toHaveCount(0);
    // The sidebar's room: into the sidebar's composer, the pane's left be.
    await drop(side.locator("[data-room]").first(), "side.png");
    await expect(chips(sideBox)).toHaveText(/side\.png/);
    await expect(chips(roomBox)).toHaveCount(1);
  });

  test("in Chat, o opens a board's channel as a pane on its board; #agents has no board to open on", async ({ page }) => {
    await open(page, `/p/${P}/chat/${AGENTS}`);
    await expect(page.locator(`[data-room-view="${AGENTS}"]`)).toBeVisible();
    await expect(page.locator("[data-room-open-pane]")).toHaveCount(0);
    await page.goto(`/p/${P}/chat/ob_00000003`);
    const asPane = page.locator('[data-room-view="ob_00000003"] [data-room-open-pane]');
    await expect(asPane).toContainText("Open as a pane");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("o");
    await expect(page).toHaveURL(new RegExp(`/boards/${PI}`));
    await expect.poll(() => posted(page)).toEqual([{ place: `board:${PI}`, change: expect.objectContaining({ op: "show", pane: expect.objectContaining({ kind: "room", ref: "ob_00000003" }) }) }]);
    await expect(page.locator('[data-room-pane="ob_00000003"]')).toBeVisible();
  });
});

test.describe("phone", () => {
  test.use(pixel7);

  test("the rooms are rows a finger's height, edge to edge", async ({ page }) => {
    await open(page, `/p/${P}/chat`);
    const row = page.locator(`[data-chat-room="${GENERAL}"]`);
    await expect(row).toBeVisible();
    const b = (await row.boundingBox())!;
    expect(b.height).toBeGreaterThanOrEqual(44);
    // Its count stays on the screen.
    const count = (await page.locator('[data-chat-room="ch_00000003"] .k-row-meta').last().boundingBox())!;
    expect(count.x + count.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  });

  test("a call on in a room: its row's 📞 and, in the room, who's on it with Join on the screen (Arugula #2216)", async ({ page }) => {
    await open(page, `/p/${P}/chat`);
    const dm = page.locator('[data-chat-room="dm_00000001"]');
    await expect(dm.locator("[data-call-live]")).toBeVisible();
    await dm.click();
    const join = page.locator('[data-call-live-bar="dm_00000001"] [data-call-join]');
    await expect(join).toBeVisible();
    // A phone has no `p`.
    await expect(join).not.toHaveAttribute("aria-keyshortcuts", /./);
    const b = (await join.boundingBox())!;
    expect(b.x + b.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  });
});

// Arugula #1610: a phone's other places have their views in a row under the
// top bar; Chat's (Activity, Saved, Threads, then its rooms) are its list,
// so each is reachable there, a finger's size, upright and on its side.
// Whether Chat gets a row too is Aaron's call (#1610's ask).
for (const [width, height] of [
  [390, 844],
  [844, 390],
] as const)
  test.describe(`phone at ${width}×${height}`, () => {
    test.use({ viewport: { width, height }, isMobile: true, hasTouch: true });

    test("every Chat view is in its list and opens from it", async ({ page }) => {
      await open(page, `/p/${P}/chat`);
      const list = page.getByRole("navigation", { name: "Rooms" });
      const views = [
        ["[data-chat-activity]", "[data-chat-activity-view]"],
        ["[data-chat-saved]", "[data-chat-saved-view]"],
        ["[data-chat-threads]", "[data-chat-threads-view]"],
      ] as const;
      await expect(list.locator(`[data-chat-room="${GENERAL}"]`)).toBeVisible();
      const rooms = await list.locator("[data-chat-room]").evaluateAll((rs) => rs.map((r) => r.getAttribute("data-chat-room")!));
      expect(rooms.length).toBeGreaterThan(3);
      for (const [row, view] of [...views, ...rooms.map((id) => [`[data-chat-room="${id}"]`, `[data-room-view="${id}"]`] as const)]) {
        const r = list.locator(row).first();
        await r.scrollIntoViewIfNeeded();
        await expect(r, row).toBeInViewport();
        expect((await r.boundingBox())!.height, row).toBeGreaterThanOrEqual(24);
        await r.tap();
        await expect(page.locator(view), row).toBeVisible();
        await page.goBack();
        await expect(list).toBeVisible();
      }
    });
  });

// A long thread opened in place scrolls, its reply box on screen (Arugula
// #1547): #agents' in its own column, a channel's beside the room, and on
// a phone either one as the whole screen.
async function longThreads(page: Page) {
  await page.evaluate(() => {
    for (const key of ["ob_00000001/2", "ch_00000001/1"]) {
      const r = window.__fx.replies[key];
      for (let i = 1; i <= 40; i++) r.push({ ...r[0], seq: 100 + i, text: `Reply ${i}: long enough to wrap once or twice on a phone, so forty of them run well past the screen.` });
    }
  });
}

for (const [where, use, touch] of [
  ["at 1440×900", { viewport: { width: 1440, height: 900 } }, false],
  ["on a phone at 390×844", phone390, true],
] as const)
  test.describe(`a long thread ${where} (#1547)`, () => {
    test.use(use);
    for (const [room, seq] of [[AGENTS, 2], [GENERAL, 1]] as const)
      test(`${room === AGENTS ? "#agents'" : "a channel's"} thread scrolls to its first message, its reply box on screen`, async ({ page }) => {
        await open(page, `/p/${P}/chat/${room}`);
        await longThreads(page);
        await page.locator(`[data-room-view="${room}"] [data-thread-footer="${seq}"]`).click();
        const thread = page.locator(`[data-thread-panel="${seq}"]`);
        await expect(thread).toContainText("Reply 40:");
        if (room === AGENTS && !touch) await expect(thread).toHaveAttribute("data-thread-in-place", "");
        await threadScrolls(page, thread, touch);
      });
  });

test.describe("A chief of staff is a person's, not a machine's (Arugula #1653)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("@ lists no machines until one is typed; Jake's chief of staff sits under Jake, wins over a machine called jake, and is sent by his account", async ({ page }) => {
    await open(page, `/p/${P}/chat/ch_00000002`);
    const view = page.locator('[data-room-view="ch_00000002"]');
    const box = view.getByRole("textbox", { name: "Message #design" });
    await box.fill("@");
    await expect(page.locator('[data-tag-option="cos"] span').last()).toHaveText("your chief of staff");
    await expect(page.locator("[data-mention-machine], [data-mention-session]")).toHaveCount(0);
    await expect(page.locator('[role="listbox"]')).not.toContainText("dust/");
    await box.fill("@ja");
    await expect(page.locator('[role="option"] b')).toHaveText(["Jake", "Jake's chief of staff"]);
    await expect(page.locator('[data-mention-cos="acct_b"] span').last()).toHaveText("@jake/cos");
    await expect(page.locator("[data-mention-machine]")).toHaveCount(0);
    await box.fill("@du");
    await expect(page.locator("[data-mention-machine]")).toHaveText([/dust/]);
    await expect(page.locator("[data-mention-session]")).toHaveCount(0);
    await box.fill("@dust/");
    await expect(page.locator("[data-mention-session]")).toHaveCount(2);
    await box.fill("Pin status? @jake/");
    await expect(page.locator('[role="option"]')).toHaveCount(1);
    await box.press("Enter");
    await expect(box).toHaveValue("Pin status? @jake/cos ");
    await box.press("Enter");
    await expect.poll(() => page.evaluate(() => window.__fx.posted.at(-1))).toEqual({ text: "Pin status? @jake/cos ", tags: [{ kind: "cos", text: "jake/cos", account: "acct_b" }] });
    await expect(view.locator('[data-msg="4"] [data-tag="cos"]')).toHaveText("@Jake's chief of staff");
  });

  test("an old @dust/… chip for a chief of staff or a lead is drawn as the role", async ({ page }) => {
    await open(page, `/p/${P}/chat/ch_00000002`);
    const old = page.locator('[data-room-view="ch_00000002"] [data-msg="3"]');
    await expect(old.locator('[data-tag="cos"]')).toHaveText(["@Sam's chief of staff", "@Sam's chief of staff"]);
    await expect(old.locator('[data-tag="lead"]')).toHaveText("@Design lift lead");
    await expect(old).not.toContainText("dust/");
  });
});

// Arugula #1880: the chief of staff stands apart, and its room says when it's live.
test.describe("the chief of staff, active and distinct (Arugula #1880)", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  for (const theme of THEMES)
    test(`its ✦ is Joy on a well, and its room's head and row say how it stands (${theme})`, async ({ page }, info) => {
      await prepare(page);
      await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
      await open(page, `/p/${P}/chat/dm_00000003`);
      await settle(page);
      const view = page.locator('[data-room-view="dm_00000003"]');
      const head = view.locator(".chat-head");
      const row = page.locator("[data-agents-staff]");
      const face = view.locator('[data-msg="4"] .msg-avatar');
      // Its face: the ✦ in Joy's gradient on a well, not an identity tint like a lead's ✻.
      await expect(face).toHaveClass(/is-chief/);
      await expect(face).not.toHaveAttribute("style", /--id/);
      await expect(face.locator(".k-chief")).toHaveText("✦");
      expect(await face.locator(".k-chief").evaluate((el) => getComputedStyle(el).backgroundImage)).toContain("gradient");
      await expect(head.locator(".k-chief")).toHaveText("✦");
      await expect(row.locator(".k-chief")).toHaveText("✦");
      // A page that can't tell how it stands says nothing.
      await expect(head).not.toHaveAttribute("data-chief-live", /./);
      await expect(head.locator("[data-chief-state]")).toHaveCount(0);
      // Working: the mark and its word in the head, an accent edge and the glow, ◉ on its row.
      await page.evaluate(() => window.__fx.chief("working"));
      await expect(head).toHaveAttribute("data-chief-live", "working");
      await expect(head.locator("[data-chief-state]")).toHaveText(/◉\s*working/);
      expect(await head.evaluate((el) => getComputedStyle(el).boxShadow)).toContain("inset");
      expect(await head.evaluate((el) => getComputedStyle(el).backgroundImage)).toContain("gradient");
      await expect(row.locator('[data-chief-live="working"] [data-state="working"]')).toHaveCount(1);
      await page.screenshot({ path: info.outputPath(`chief-working-${theme}.png`) });
      // Idle: ○ idle, a faint edge, no glow, nothing on its row.
      await page.evaluate(() => window.__fx.chief("idle"));
      await expect(head.locator("[data-chief-state]")).toHaveText(/○\s*idle/);
      await expect(head.locator("[data-chief-state]")).toHaveAttribute("title", "wakes on its own");
      expect(await head.evaluate((el) => getComputedStyle(el).backgroundImage)).toBe("none");
      await expect(row.locator("[data-state]")).toHaveCount(0);
      // Asleep: ▲ asleep, and the ✦ goes faint in the head and on its row.
      await page.evaluate(() => window.__fx.chief("asleep"));
      await expect(head.locator("[data-chief-state]")).toHaveText(/▲\s*asleep/);
      await expect.poll(() => head.evaluate((el) => getComputedStyle(el).boxShadow)).toBe("none");
      for (const at of [head, row]) expect(await at.locator(".k-chief").evaluate((el) => getComputedStyle(el).backgroundImage)).toBe("none");
      await page.screenshot({ path: info.outputPath(`chief-asleep-${theme}.png`) });
    });
});

// Arugula #1875: sending a message flashed a left-right scrollbar under the
// stream: the post slides in from 24px right (the kit's news, data-arrive)
// past the list's edge. Every frame from the send until the list settles, no
// box in the room that can scroll across (the list, the composer; not one in
// a message), nor the page, is wider inside than it is; the slide still
// plays, clipped by the list as before.
async function watchOverflow(page: Page, root: string) {
  await page.evaluate((root) => {
    const seen: string[] = [];
    const arrived = { now: false };
    const name = (el: Element) => `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ""}${el.classList.length ? `.${[...el.classList].join(".")}` : ""}`;
    const widest = (el: Element) => {
      let w: Element = el;
      for (const c of el.querySelectorAll("*")) if (c.getBoundingClientRect().right > w.getBoundingClientRect().right) w = c;
      return `${name(w)} (${Math.round(w.getBoundingClientRect().right - el.getBoundingClientRect().right)}px over)`;
    };
    const check = () => {
      if (document.querySelector(`${root} [data-msg][data-arrive]`)) arrived.now = true;
      const top = document.scrollingElement!;
      if (top.scrollWidth > top.clientWidth) seen.push(`page: ${widest(document.body)}`);
      for (const el of document.querySelectorAll(`${root}, ${root} *`)) {
        const x = getComputedStyle(el).overflowX;
        // A message's own boxes (a table, code) scroll across on purpose.
        if ((x === "auto" || x === "scroll") && !el.closest("[data-msg]") && el.scrollWidth > el.clientWidth) seen.push(`${name(el)}: ${widest(el)}`);
      }
    };
    let on = true;
    const frame = () => {
      check();
      if (on) requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
    (window as unknown as { __overflow: { seen: string[]; arrived: { now: boolean }; stop: () => void } }).__overflow = { seen, arrived, stop: () => (on = false) };
  }, root);
  return async () => {
    // Long enough for the list to settle: its scroll, the receipt, the composer.
    await page.waitForTimeout(800);
    return page.evaluate(() => {
      const o = (window as unknown as { __overflow: { seen: string[]; arrived: { now: boolean }; stop: () => void } }).__overflow;
      o.stop();
      return { arrived: o.arrived.now, overflow: [...new Set(o.seen)] };
    });
  };
}

for (const [width, height] of [
  [1440, 900],
  [390, 844],
] as const)
  test.describe(`sending at ${width}×${height}`, () => {
    test.use({ viewport: { width, height } });

    for (const [room, text] of [
      [GENERAL, "Shipping the fix now."],
      [AGENTS, "Deploying web at 12:30. @A2P please rebase"],
    ] as const)
      test(`a message sent in ${room === AGENTS ? "#agents" : "#general"} never makes the stream or the composer scroll across (Arugula #1875)`, async ({ page }) => {
        await open(page, `/p/${P}/chat/${room}`);
        const view = page.locator(`[data-room-view="${room}"]`);
        const box = view.getByRole("textbox", { name: /^Message / });
        await expect(box).toBeVisible();
        await expect(view.locator("[data-msg]").first()).toBeVisible();
        const before = await view.locator("[data-msg]").count();
        await box.fill(text);
        const stop = await watchOverflow(page, `[data-room-view="${room}"]`);
        await box.press("Enter");
        await expect(view.locator("[data-msg]")).toHaveCount(before + 1);
        expect(await stop()).toEqual({ arrived: true, overflow: [] });
      });
  });

// What a message can hold is never wider than the list, so the list clipping
// across (Arugula #1875) hides nothing: a wide table and a long code line
// scroll in their own boxes, a long link or word wraps, a board's link is a
// chip. (Pictures and link cards are max-width: 100%, style.css.)
test.describe("sending wide things at 390×844", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("nothing a message holds is wider than the list it's in (Arugula #1875)", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}`);
    const view = page.locator(`[data-room-view="${GENERAL}"]`);
    const box = view.getByRole("textbox", { name: /^Message / });
    await expect(box).toBeVisible();
    await expect(view.locator("[data-msg]").first()).toBeVisible();
    const before = await view.locator("[data-msg]").count();
    const cols = Array.from({ length: 12 }, (_, i) => `column ${i + 1}`);
    const text = [
      `https://example.com/${"a-very-long-path-segment/".repeat(12)}?q=${"x".repeat(80)}`,
      "Supercalifragilistic".repeat(8),
      `https://app.arugula.io/p/${P}/boards/brd_00000000000000000000000000000002`,
      "",
      `| ${cols.join(" | ")} |`,
      `|${" --- |".repeat(cols.length)}`,
      `| ${cols.map((c) => `${c} value`).join(" | ")} |`,
      "",
      "```",
      `const line = "${"wide ".repeat(60)}";`,
      "```",
    ].join("\n");
    await box.fill(text);
    const stop = await watchOverflow(page, `[data-room-view="${GENERAL}"]`);
    await box.press("Enter");
    const sent = view.locator("[data-msg]").nth(before);
    await expect(sent.locator("table")).toBeVisible();
    await expect(sent.locator("pre")).toBeVisible();
    expect((await stop()).overflow).toEqual([]);
    // Settled: what's in the list fits it, scrollbar or not.
    const list = view.locator(".thread-list");
    expect(await list.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    // The table and the code scroll in their own boxes.
    for (const own of [sent.locator(".md-table"), sent.locator("pre").first()]) expect(await own.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  });
});
