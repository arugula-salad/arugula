// Chat's Doc and board chips (Arugula #1749), on their fixture page: a Doc's
// link, a board's link and a bare id draw as their kind's icon and title,
// linking to the page (a Doc's key kept), and a board's chip takes the place
// of its card; one control gives no chip for, as for a reader who can't see
// it, stays the plain link and id.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const DOC = "pdc_5e6462e79e533c63e3fec028408b9409";
const BOARD = "brd_d7347ed60e3b735391e8ce076e807e06";
const HIDDEN = "pdc_00000000000000000000000000000001";
const DOC_LINK = `https://app.arugula.io/p/prj_3e5d802cb4b08d43/docs/${DOC}-design-pass`;
const BOARD_LINK = `https://app.arugula.io/boards/${BOARD}`;
const DOC_PAGE = `https://app.arugula.io/p/prj_3e5d802cb4b08d43/docs/${DOC}`;
const BOARD_PAGE = `https://app.arugula.io/p/prj_3e5d802cb4b08d43/boards/${BOARD}`;
const doc = (ref: string) => ({ ref, kind: "doc", id: DOC, title: "Design pass: v7", url: DOC_PAGE });
const board = (ref: string) => ({ ref, kind: "board", id: BOARD, title: "Design lift (web)", url: BOARD_PAGE });
const boardCard = { kind: "board", url: BOARD_LINK, title: "Design lift (web)", goal: null, done: 1, review: 0, doing: 1, total: 2, needs_you: 0, lead: null, closed: false, note: null, at: Date.now() };
const answer = {
  web: true,
  previews: {
    "2": [boardCard],
    "5": [boardCard],
  },
  // Message 4's Doc is one the reader can't see: control says nothing of it.
  chips: { "1": [doc(DOC_LINK)], "2": [board(BOARD_LINK)], "3": [doc(DOC), board(BOARD)], "6": [doc(DOC)] },
};

for (const theme of ["dark", "light"]) {
  test(`${theme}: a Doc's or a board's link or id is its title in a chip, and one the reader can't see stays plain`, async ({ page }, info) => {
    const body = await fixturePage("./link-chips-page.tsx");
    await page.route("**/link-chips.html*", (r) => r.fulfill({ contentType: "text/html", body }));
    await page.route("**/api/chat/rooms/room_chips/previews*", (r) => r.fulfill({ json: answer }));
    await page.goto(`/link-chips.html?theme=${theme}`);
    const msg = (seq: number) => page.locator(`.thread-msg[data-seq="${seq}"]`);

    // A Doc's link: its title, opening as written, its key with it.
    const docChip = msg(1).locator('[data-link-chip="doc"]');
    await expect(docChip).toHaveText("Design pass: v7");
    await expect(docChip).toHaveAttribute("href", `${DOC_LINK}#k=a-key_`);
    await expect(docChip).not.toHaveAttribute("target", "_blank");
    await expect(docChip.getByRole("img", { name: "Doc" })).toBeVisible();
    await expect(msg(1)).not.toContainText(DOC);
    await expect(msg(1)).toContainText("the plan is in Design pass: v7.");

    // A board's link: its title in the text, and no card of it too.
    const boardChip = msg(2).locator('[data-link-chip="board"]');
    await expect(boardChip).toHaveText("Design lift (web)");
    await expect(boardChip).toHaveAttribute("href", BOARD_LINK);
    await expect(boardChip.getByRole("img", { name: "board" })).toBeVisible();
    await expect(msg(2).locator("[data-link-card-board]")).toHaveCount(0);
    // One control gives no chip for still has its card (an older control's answer).
    await expect(msg(5).locator("[data-link-card-board]")).toBeVisible();
    await expect(msg(5).locator("[data-link-chip]")).toHaveCount(0);

    // Bare ids: chips to their pages; one in code stays code.
    await expect(msg(3).locator('[data-link-chip="doc"]')).toHaveAttribute("href", DOC_PAGE);
    await expect(msg(3).locator('[data-link-chip="board"]')).toHaveAttribute("href", BOARD_PAGE);
    await expect(msg(3).locator("code")).toHaveText(BOARD);

    // One the reader can't see: the plain link and id, and no title.
    await expect(msg(4).locator("[data-link-chip]")).toHaveCount(0);
    await expect(msg(4).locator("a")).toHaveAttribute("href", `https://app.arugula.io/p/prj_9/docs/${HIDDEN}`);
    await expect(msg(4)).toContainText(`or ${HIDDEN}`);

    // A title written before its own chip is said once, by the chip (Arugula #2445); another name stays.
    await expect(msg(6).locator('[data-link-chip="doc"]')).toHaveCount(2);
    await expect(msg(6)).toHaveText("notes: Design pass: v7, and Old name (Design pass: v7)");

    await page.locator("[data-chips]").screenshot({ path: info.outputPath(`link-chips-${theme}.png`) });
  });
}
