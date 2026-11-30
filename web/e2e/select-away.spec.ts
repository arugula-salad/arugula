// Picking a machine control said was away dials it at once (Arugula #1647).
// On control's page, with nothing shown, the shown machine's client is the
// first one listed. Its first dial can hear the machine isn't on the relay
// yet, and then it waits for the slow try. Picking that machine (as
// `hosts.select` does) used to keep that client waiting: it was already the
// machine's, so nothing was made or dialed. Now a pick is an open. On the
// fixture page (select-away-page.tsx); this spec plays control's shared
// relay socket.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const CLOSE = 3;
const OPEN_WAKE = 5;

test("picking a machine control said was away dials it at once", async ({ page }) => {
  let dials = 0;
  await page.routeWebSocket(/\/api\/relay\/m$/, (ws) => {
    ws.onMessage((m) => {
      if (typeof m === "string") return;
      const f = new Uint8Array(m);
      if (f[0] !== OPEN && f[0] !== OPEN_WAKE) return;
      dials++;
      // What control's relay says of a daemon that isn't on it yet
      // (crates/control/src/relay.rs).
      const why = new TextEncoder().encode("that daemon isn't connected to the relay");
      const close = new Uint8Array(5 + why.length);
      close[0] = CLOSE;
      new DataView(close.buffer).setUint32(1, new DataView(f.buffer, f.byteOffset).getUint32(1));
      close.set(why, 5);
      ws.send(Buffer.from(close));
    });
  });
  await page.clock.install();
  const body = await fixturePage("./select-away-page.tsx");
  await page.route(/\/select-away$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/select-away");

  // The first one listed is dialed, and hears it's away.
  await expect.poll(() => dials).toBe(1);
  await expect.poll(() => page.evaluate(() => window.__fx.away())).toBe("off");

  // A couple of seconds on, and the list again unchanged: not dialed again.
  await page.clock.runFor(2000);
  await page.evaluate(() => window.__fx.refresh());
  await page.clock.runFor(500);
  await page.waitForTimeout(300);
  expect(dials).toBe(1);

  // Picking it dials it now, not at the slow try.
  await page.evaluate(() => window.__fx.select("mac"));
  await expect.poll(() => dials, { timeout: 2000 }).toBe(2);
});
