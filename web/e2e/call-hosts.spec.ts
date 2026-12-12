// A thread's call outside Chat (Arugula #1921): the 📞 sits in the head of
// an issue's page and the agent panel's room where control says the reader
// may call (`ChatRoom.call`), says how many are on the call before you join
// (people and characters, Arugula #2016), and a click puts
// the call bar under that head, not in the page's dock. Nothing here reaches
// LiveKit: control's answer is a refusal, so the bar says why, loud, and
// Close takes it away. The call itself is chat-call.spec.ts's.

import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { overview, P } from "./overview-fixture";

/** Control refuses the call as it does with no LiveKit set up. */
const REFUSAL = "voice calls aren't set up here";

async function bar(page: Page, under: string, room: string) {
  const ended = page.locator(`${under} [data-call="${room}"][data-call-phase="ended"]`);
  await expect(ended).toBeVisible();
  await expect(ended).toHaveAttribute("role", "alert");
  await expect(ended.locator("[data-call-ended]")).toContainText(REFUSAL);
  await expect(page.locator("[data-call-dock]")).toHaveCount(0);
  await ended.locator("[data-call-dismiss]").click();
  await expect(page.locator(`[data-call="${room}"]`)).toHaveCount(0);
}

test("an issue's page has its thread's 📞 in its head, and the call bar under it", async ({ page }) => {
  const body = await fixturePage("./native-issue-page.tsx");
  await page.route("**/native-issue.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.route("**/api/chat/rooms/ob_call/call", (r) => r.fulfill({ status: 503, json: { error: REFUSAL } }));
  await page.goto("/native-issue.html#call");
  const call = page.locator('.issue-head .issue-actions [data-call-start="ob_call"]');
  // Ada and her character, Chief (Arugula #2016).
  await expect(call).toHaveAttribute("aria-label", "Join the call (2 in it)");
  await expect(call).toHaveAttribute("data-call-on", "2");
  await expect(call).toHaveAttribute("title", "Join the call (2 in it): Ada, Chief");
  // No key outside Chat: `p` there is the page's own.
  await expect(call).not.toHaveAttribute("aria-keyshortcuts", /./);
  // Under the head, who's on it, with Join (Arugula #2216).
  const strip = page.locator('[data-issue] [data-call-live-bar="ob_call"]');
  await expect(strip.locator("[data-call-live-who]")).toHaveText("Ada and Chief");
  await expect(strip.locator("[data-call-join]")).not.toHaveAttribute("aria-keyshortcuts", /./);
  await call.click();
  await expect(strip).toHaveCount(0);
  await bar(page, "[data-issue]", "ob_call");
  await expect(strip).toBeVisible();
});

test.describe("the Overview", () => {
  // As panel.spec.ts: the page reaches the suite's daemon on loopback.
  test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

  test("the agent panel's room has its 📞 in the panel's head, and the call bar under it", async ({ page }) => {
    await overview(page);
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    await page.evaluate(
      ({ P, REFUSAL }) => {
        const room = { id: "dm_cos", kind: "dm", team: "t", name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_geek", machine_name: "geek", session: "cos" }, call: { people: [] } };
        const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
        const before = window.fetch;
        window.fetch = async (input, init) => {
          const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
          if (url.pathname === "/api/chat/rooms/dm_cos/messages") return json({ room, messages: [], more: false });
          if (url.pathname === "/api/chat/rooms/dm_cos/call") return json({ error: REFUSAL }, 503);
          return before(input, init);
        };
        const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
        c.on = true;
        c.rooms = [...c.rooms, room];
        c.emit();
      },
      { P, REFUSAL },
    );
    const call = page.locator('[data-kit=panel] [data-panel-head] [data-call-start="dm_cos"]');
    await expect(call).toHaveAttribute("aria-label", "Start a call");
    await call.click();
    await bar(page, "[data-kit=panel] .k-panel-lede", "dm_cos");
  });
});
