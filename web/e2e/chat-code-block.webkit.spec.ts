// A fenced block of one line in chat (Arugula #2371): the line shows whole in
// a room, a thread and a DM, short or scrolling sideways. In WebKit, whose
// scrollbars overlay as Safari's and the iPhone's do: a long line's bar has a
// row of its own under the line, where it was drawn over the line. On the
// chat page's fixture (chat-page.tsx), as chat-page.spec.ts.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const GENERAL = "ch_00000001";

for (const [width, height] of [
  [1440, 900],
  [390, 844],
] as const)
  test.describe(`a one-line code block at ${width}×${height}`, () => {
    test.use({ viewport: { width, height } });

    for (const where of ["room", "thread", "DM"] as const)
      test(`in a ${where}, its line shows whole (Arugula #2371)`, async ({ page }) => {
        const room = where === "DM" ? "dm_00000001" : GENERAL;
        const body = await fixturePage("./chat-page.tsx", { appLast: true });
        await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
        await page.goto(`/p/${P}/chat/${room}${where === "thread" ? "?thread=1" : ""}`);
        const place = page.locator(where === "thread" ? '[data-thread-panel="1"]' : `[data-room-view="${room}"]`);
        const box = place.getByRole("textbox", { name: where === "thread" ? "Reply in thread" : /^Message / });
        await expect(box).toBeVisible();
        const long = `./target/release/arugulad --listen 127.0.0.1:7683 --state-dir ${"/tmp/state".repeat(16)}`;
        await box.fill(["```", "npm run build", "```", "", "```", long, "```"].join("\n"));
        await box.press("Enter");
        const pres = place.locator("[data-msg]").last().locator(".md-code pre");
        await expect(pres).toHaveCount(2);
        const seen = await pres.evaluateAll((els) =>
          els.map((pre) => {
            const range = document.createRange();
            range.selectNodeContents(pre);
            const line = range.getBoundingClientRect();
            const top = pre.getBoundingClientRect().top + pre.clientTop;
            const s = getComputedStyle(pre);
            return {
              inside: line.top >= top && line.bottom <= top + pre.clientHeight,
              tall: pre.clientHeight >= Math.floor(parseFloat(s.lineHeight) + parseFloat(s.paddingTop) + parseFloat(s.paddingBottom)),
              scrolls: pre.scrollWidth > pre.clientWidth,
              barRow: pre.offsetHeight - pre.clientHeight - 2 * pre.clientTop > 0,
            };
          }),
        );
        expect(seen).toEqual([
          { inside: true, tall: true, scrolls: false, barRow: false },
          { inside: true, tall: true, scrolls: true, barRow: true },
        ]);
      });
  });
