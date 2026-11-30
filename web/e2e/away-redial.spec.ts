// Machines control says are away (Arugula #1647): one asleep, one whose
// daemon isn't on the relay. The page used to redial both every five
// seconds or so, for as long as it was open, and log each try. Now it
// waits for control's presence to say one is up and dials it then, once,
// and says each machine's state in the console once. On the fixture page
// (away-redial-page.tsx); this spec plays control's shared relay socket.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const CLOSE = 3;
const OPEN_WAKE = 5;
/** What control's relay says of each (crates/control/src/relay.rs). */
const SAYS: Record<string, string> = {
  m_asleep: "that machine is asleep: open it to wake it",
  m_off: "that daemon isn't connected to the relay",
};

test("machines control says are away aren't redialed, and one is dialed once presence says it's up", async ({ page }) => {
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
  await page.clock.install();
  const body = await fixturePage("./away-redial-page.tsx");
  await page.route(/\/away$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/away");

  // Each is dialed once and hears it's away.
  await expect.poll(() => ({ ...dials })).toEqual({ m_asleep: 1, m_off: 1 });
  await expect.poll(() => lines.length).toBe(2);

  // Half a minute on: neither is dialed again.
  for (let s = 0; s < 30; s++) await page.clock.runFor(1000);
  await page.waitForTimeout(500);
  expect(dials).toEqual({ m_asleep: 1, m_off: 1 });

  // Control's presence says the asleep one is up: it's dialed once, within
  // about a second, and the other isn't.
  await page.evaluate(() => window.__fx.up("m_asleep"));
  await page.clock.runFor(1000);
  await expect.poll(() => ({ ...dials })).toEqual({ m_asleep: 2, m_off: 1 });
  // Asleep again: the same state, so nothing more in the console.
  for (let s = 0; s < 10; s++) await page.clock.runFor(1000);
  await page.waitForTimeout(500);
  expect(dials).toEqual({ m_asleep: 2, m_off: 1 });
  expect(lines.filter((l) => l.includes("e2e:m_asleep"))).toHaveLength(1);
  expect(lines.filter((l) => l.includes("e2e:m_off"))).toHaveLength(1);
});
