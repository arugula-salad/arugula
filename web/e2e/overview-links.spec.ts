// A page that only lists machines opens no machine's full link, and wakes
// none (Arugula #1658). The app's machines boot for the Overview too, and
// their shown machine's client, the first one listed's while none is
// online, used to dial at once: a second link beside the fleet's summary
// one, and a wake that woke a hosted machine asleep. Now it dials once a
// machine's page shows it, waking it then. On the fixture page
// (overview-links-page.tsx); this spec plays control's shared relay socket.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const CLOSE = 3;
const OPEN_WAKE = 5;
/** What control's relay says of each (crates/control/src/relay.rs). */
const SAYS: Record<string, string> = {
  m_box: "that machine is asleep: open it to wake it",
  m_mac: "that daemon isn't connected to the relay",
};

test("a page that only lists machines opens one link to each and wakes none", async ({ page }) => {
  const opens: Record<string, number> = {};
  const wakes: Record<string, number> = {};
  await page.routeWebSocket(/\/api\/relay\/m$/, (ws) => {
    ws.onMessage((m) => {
      if (typeof m === "string") return;
      const f = new Uint8Array(m);
      if (f[0] !== OPEN && f[0] !== OPEN_WAKE) return;
      const chan = new DataView(f.buffer, f.byteOffset).getUint32(1);
      const id = new TextDecoder().decode(f.subarray(5));
      const n = f[0] === OPEN ? opens : wakes;
      n[id] = (n[id] ?? 0) + 1;
      const why = new TextEncoder().encode(SAYS[id] ?? "no such daemon");
      const close = new Uint8Array(5 + why.length);
      close[0] = CLOSE;
      new DataView(close.buffer).setUint32(1, chan);
      close.set(why, 5);
      ws.send(Buffer.from(close));
    });
  });
  const body = await fixturePage("./overview-links-page.tsx");
  await page.route(/\/overview-links$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/overview-links");
  await expect.poll(() => page.evaluate(() => window.__fx.booted)).toBe(true);

  // The fleet's summary link to each, and nothing else: no wake.
  await expect.poll(() => ({ ...opens })).toEqual({ m_box: 1, m_mac: 1 });
  await page.waitForTimeout(1500);
  expect({ opens, wakes }).toEqual({ opens: { m_box: 1, m_mac: 1 }, wakes: {} });
  expect(await page.evaluate(() => window.__fx.shown())).toBe("m_box");

  // Its machine's page shown: the machine is dialed now, and woken.
  await page.evaluate(() => window.__fx.show());
  await expect.poll(() => ({ ...wakes }), { timeout: 2000 }).toEqual({ m_box: 1 });
  expect(opens).toEqual({ m_box: 1, m_mac: 1 });
});
