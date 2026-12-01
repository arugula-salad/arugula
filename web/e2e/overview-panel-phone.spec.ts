// The Overview's agent panel on a phone, either way up, and at mid widths
// (Arugula #1618, the #1550 audit's O1): one column, and the panel keeps a
// height of its own, its transcript and its composer both in it. Over the
// suite's daemon (./overview-fixture.ts), the chief of staff's room with a
// long transcript.
import { expect, test, type Page } from "@playwright/test";
import { overview, ovView, P } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

async function longStaffRoom(page: Page) {
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate((P) => {
    const room = { id: "dm_cos", kind: "dm", team: "t", name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 30, read: 30, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_geek", machine_name: "geek", session: "cos" } };
    const said = Array.from({ length: 30 }, (_, i) => ({ seq: i + 1, at: Date.now() - (30 - i) * 60_000, author: "acct_me", name: "Me's agent on geek", text: `Line ${i + 1}: a board moved, and its lead says why in a sentence long enough to wrap.`, quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_geek", machine_name: "geek" }, reactions: [], files: [], pinned: false, also: false }));
    const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
    const before = window.fetch;
    window.fetch = async (input, init) => {
      const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
      if (url.pathname === "/api/chat/rooms/dm_cos/messages") return json({ room, messages: said, more: false });
      return before(input, init);
    };
    const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
    c.on = true;
    c.rooms = [...c.rooms, room];
    c.emit();
  }, P);
}

const SIZES = [
  { name: "a phone at 390×844", viewport: { width: 390, height: 844 }, touch: true },
  { name: "a phone at 844×390", viewport: { width: 844, height: 390 }, touch: true },
  { name: "a window 900 wide", viewport: { width: 900, height: 800 }, touch: false },
];

for (const size of SIZES)
  test.describe(size.name, () => {
    test.use({ viewport: size.viewport, hasTouch: size.touch, isMobile: size.touch });

    test("the panel keeps its height: the transcript and the composer both in it", async ({ page }, info) => {
      test.setTimeout(90_000);
      await overview(page);
      // On a phone it's its own view (Arugula #1714).
      await ovView(page, "Chief of staff");
      await longStaffRoom(page);
      const panel = page.locator("[data-kit=panel]");
      await expect(panel.locator('[data-ov-staff="dm_cos"]')).toContainText("Line 30");
      await panel.scrollIntoViewIfNeeded();
      const box = (await panel.boundingBox())!;
      // Most of the window's height, however short the window.
      expect(box.height).toBeGreaterThanOrEqual(size.viewport.height * 0.55);
      const list = (await panel.locator(".thread-list").first().boundingBox())!;
      // A few lines at least, over the composer (it was one clipped line at 844×390).
      expect(list.height).toBeGreaterThanOrEqual(60);
      const compose = panel.getByRole("textbox").last();
      await compose.scrollIntoViewIfNeeded();
      const c = (await compose.boundingBox())!;
      const p = (await panel.boundingBox())!;
      expect(c.y + c.height).toBeLessThanOrEqual(p.y + p.height + 1);
      expect(c.y + c.height).toBeLessThanOrEqual(size.viewport.height + 1);
      await page.screenshot({ path: info.outputPath("overview-panel.png") });
    });
  });
