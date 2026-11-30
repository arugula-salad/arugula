// Machines control says are away (Arugula #1647): one asleep, one whose
// daemon isn't on the relay. The page used to redial both every five
// seconds or so, for as long as it was open, and log each try. Now it
// waits for control's presence to say one is up and dials it then, once,
// and says each machine's state in the console once. In case that word is
// missed it tries again after 5 s, then 10 s, 20 s... up to about ten
// minutes, from the start again once it's said up or opened (#1652). On
// the fixture page (away-redial-page.tsx); this spec plays control's
// shared relay socket.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const CLOSE = 3;
const OPEN_WAKE = 5;
/** The slow tries' delays (#1652): 5 s, twice as long each time, at most
 * ten minutes. Jitter is held at none (`Math.random` is 0.5). */
const DELAYS = [5, 10, 20, 40, 80, 160, 320, 600, 600].map((s) => s * 1000);
/** What control's relay says of each (crates/control/src/relay.rs). */
const SAYS: Record<string, string> = {
  m_asleep: "that machine is asleep: open it to wake it",
  m_off: "that daemon isn't connected to the relay",
};

test("machines control says are away are tried again slower and slower, and from the start once said up or opened", async ({ page }) => {
  const dials: Record<string, number> = { m_asleep: 0, m_off: 0 };
  await page.routeWebSocket(/\/api\/relay\/m$/, (ws) => {
    ws.onMessage((m) => {
      if (typeof m === "string") return;
      const f = new Uint8Array(m);
      if (f[0] !== OPEN && f[0] !== OPEN_WAKE) return;
      const chan = new DataView(f.buffer, f.byteOffset).getUint32(1);
      const id = new TextDecoder().decode(f.subarray(5));
      dials[id] = (dials[id] ?? 0) + 1;
      const why = new TextEncoder().encode(SAYS[id] ?? "no such daemon");
      const close = new Uint8Array(5 + why.length);
      close[0] = CLOSE;
      new DataView(close.buffer).setUint32(1, chan);
      close.set(why, 5);
      ws.send(Buffer.from(close));
    });
  });
  const lines: string[] = [];
  page.on("console", (m) => {
    if (m.text().startsWith("arugula: link to e2e:")) lines.push(m.text());
  });
  await page.addInitScript(() => {
    Math.random = () => 0.5;
  });
  await page.clock.install();
  const body = await fixturePage("./away-redial-page.tsx");
  await page.route(/\/away$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/away");

  // Each is dialed once and hears it's away.
  await expect.poll(() => ({ ...dials })).toEqual({ m_asleep: 1, m_off: 1 });
  await expect.poll(() => lines.length).toBe(2);

  // The slow tries back off, both machines alike: not a second early,
  // and within a second of each delay.
  const tries = async (ms: number, want: Record<string, number>) => {
    const before = { ...dials };
    await page.clock.runFor(ms - 500);
    await page.waitForTimeout(300);
    expect(dials).toEqual(before);
    await page.clock.runFor(1000);
    await expect.poll(() => ({ ...dials })).toEqual(want);
  };
  for (const [i, ms] of DELAYS.entries()) await tries(ms, { m_asleep: 2 + i, m_off: 2 + i });
  const n = 1 + DELAYS.length;

  // Control's presence says the asleep one is up: it's dialed once, within
  // about a second, and the other isn't.
  await page.evaluate(() => window.__fx.up("m_asleep"));
  await page.clock.runFor(1000);
  await expect.poll(() => ({ ...dials })).toEqual({ m_asleep: n + 1, m_off: n });
  // Asleep again: its slow tries start from 5 s again.
  await tries(5000, { m_asleep: n + 2, m_off: n });
  await tries(10_000, { m_asleep: n + 3, m_off: n });

  // The person opens the one off the relay: it's dialed now, and its slow
  // tries start from 5 s again too.
  await page.evaluate(() => window.__fx.open("m_off"));
  await expect.poll(() => ({ ...dials })).toEqual({ m_asleep: n + 3, m_off: n + 1 });
  await tries(5000, { m_asleep: n + 3, m_off: n + 2 });

  // The same state all along, so nothing more in the console.
  expect(lines.filter((l) => l.includes("e2e:m_asleep"))).toHaveLength(1);
  expect(lines.filter((l) => l.includes("e2e:m_off"))).toHaveLength(1);
});
