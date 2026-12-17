// Comments on a Doc (#1258): a click on a paragraph opens a box in the
// margin beside it, Save posts a message to the Doc's thread whose text links
// to the section, quotes the paragraph and mentions the agent session that
// wrote the Doc, and the comment then sits in the margin at that paragraph.
// On the platform's Doc page (#971's fixture page) and on the Doc's embed
// page for the app's web view (shell/doc-embed.tsx), where a link goes to the
// app as an intent and a phone's width lists the comments under the Doc. The
// platform's answers, the thread's included, are this spec's.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { agentAnswers, answers, comment, commentOn, DOC, embed, expectAnchored, longDoc, PARA, reply, SITE, told } from "./doc-comments-steps";

test("on the Doc's page, a comment on a paragraph is posted to its thread for the agent, and sits beside it", async ({ page }) => {
  const posted = await answers(page);
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto(`/p/${SITE}/docs/${DOC}`);
  await expect(page.locator("[data-doc-margin]")).toContainText("geek/docs-agent sees it");
  await comment(page, "Even photos?");
  expectAnchored(posted, `${new URL(page.url()).origin}/p/${SITE}/docs/${DOC}`);
  const card = page.locator("[data-doc-comment='1']");
  await expect(card).toContainText("Even photos?");
  await expect(card).not.toContainText("On “What it does”");
  await expect(card).toHaveAttribute("data-anchored", "");
  // Beside its paragraph: their tops line up.
  const para = page.locator(".doc-body p", { hasText: "Replies you send" });
  await expect(para).toHaveClass(/doc-commented-p/);
  // It glides there as the box goes (Arugula #2277).
  await expect.poll(async () => Math.abs((await top(para)) - (await top(card)))).toBeLessThan(4);
  const [p, c] = [await para.boundingBox(), await card.boundingBox()];
  expect(c!.x).toBeGreaterThan(p!.x + p!.width);
});

test("a Doc its chief of staff wrote says the Chief of staff sees a comment, never its project's id, and the mention still reaches its tab (Arugula #1561)", async ({ page }) => {
  const posted = await answers(page, `Chief of staff · ${SITE}`);
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(`/p/${SITE}/docs/${DOC}`);
  const margin = page.locator("[data-doc-margin]");
  await expect(margin).toContainText("Tap a paragraph to comment. Chief of staff sees it.");
  await expect(margin).not.toContainText("prj_");
  await comment(page, "Even photos?");
  expect(posted[0]!.text).toMatch(new RegExp(`@geek/chief-of-staff-${SITE.replace("_", "-")}$`));
});

test("the embed page is the Doc alone, its links go to the app, and a comment saves", async ({ page }) => {
  const posted = await answers(page);
  await embed(page, 1024);
  await expect(page.locator(".rail, .platform-bar, [data-first-run]")).toHaveCount(0);
  await expect.poll(() => told(page)).toContainEqual({ kind: "ready", title: "Chat on a bad network" });
  await page.getByRole("link", { name: "the board" }).click();
  await expect.poll(() => told(page)).toContainEqual({ kind: "board", project: SITE, id: "brd_aaaa0003", url: `https://app.test/p/${SITE}/boards/brd_aaaa0003` });
  expect(page.url()).toContain(`/docs/${DOC}`);
  await comment(page, "Even photos?");
  expectAnchored(posted, `https://app.test/p/${SITE}/docs/${DOC}`);
  await expect(page.locator("[data-doc-margin] [data-doc-comment='1']")).toContainText("Even photos?");
});

test("on a phone's width the comments are listed under the Doc, and the box comes up from the bottom", async ({ page }) => {
  const posted = await answers(page);
  await embed(page, 390);
  await expect(page.locator("[data-doc-margin]")).toHaveCount(0);
  await comment(page, "Even photos?");
  expect(posted).toHaveLength(1);
  const list = page.locator("[data-doc-comment-list]");
  await expect(list).toContainText("Comments (1)");
  await expect(list.locator("[data-doc-comment='1']")).toContainText(PARA);
});

// Arugula #2276: a person replies in a comment's thread from the page, as the
// agent does, and the reply mentions the Doc's agent so it's told.
for (const [width, where] of [
  [1280, "beside the Doc"],
  [390, "on a phone's width"],
] as const) {
  test(`${where}, a person replies in a comment's thread after the agent has, and the agent is told`, async ({ page }) => {
    const posted = await answers(page);
    await embed(page, width);
    await comment(page, "Even photos?");
    agentAnswers(posted, 1, "Yes, photos queue too.");
    await page.reload();
    const card = page.locator("[data-doc-comment='1']");
    await expect(card.locator("[data-doc-comment-reply='2']")).toContainText("Yes, photos queue too.");
    await reply(page, 1, "And videos?");
    expect(posted).toHaveLength(3);
    expect(posted[2]).toMatchObject({ parent: 1, text: "And videos?\n\n@geek/docs-agent", also: false });
    await expect(card.locator("[data-doc-comment-reply]")).toHaveCount(2);
  });
}

// Arugula #2277: on a long Doc with many comments, the margin follows the
// reading. The comment for the passage in view sits level with it, the
// others make room only as far as they overlap, the margin never makes the
// page longer than the Doc, and choosing a comment or its paragraph brings
// the other beside it.
const SECTIONS = 12;
/** Long enough that a card is taller than its paragraph, so the cards beside
 * neighbouring paragraphs overlap and must make room. */
const long = (s: string) => `${s} ${"More to say about it, at some length. ".repeat(5)}`;
const many = () => [
  commentOn(1, 1, long("First words.")),
  commentOn(1, 2, long("Right under the first.")),
  commentOn(1, 3, long("And under that.")),
  commentOn(6, 3, long("In the middle.")),
  commentOn(SECTIONS, 2, "Near the end."),
  commentOn(SECTIONS, 5, "The very last."),
  commentOn(SECTIONS, 5, "Another on the last."),
];
const para = (page: Page, sec: number, part: number) => page.locator(".doc-body p", { hasText: `Section ${sec}, part ${part}.` });
const top = async (l: Locator) => (await l.boundingBox())?.y ?? NaN;
/** Comment `seq` is level with its paragraph, and in the window. */
async function beside(page: Page, seq: number, sec: number, part: number) {
  const card = page.locator(`[data-doc-margin] [data-doc-comment='${seq}']`);
  await expect.poll(async () => Math.abs((await top(card)) - (await top(para(page, sec, part))))).toBeLessThan(4);
  await expect(card).toBeInViewport();
}

for (const where of ["page", "embed"] as const) {
  test(`on the Doc's ${where}, the comment for the passage you're reading sits beside it as you scroll, and the margin ends with the Doc`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await answers(page, "Docs Agent", longDoc(SECTIONS), many());
    if (where === "embed") await embed(page, 1280);
    else {
      const body = await fixturePage("./move-to-project-page.tsx");
      await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
      await page.setViewportSize({ width: 1280, height: 900 });
      await page.goto(`/p/${SITE}/docs/${DOC}`);
    }
    await expect(page.locator("[data-doc-margin] [data-doc-comment]")).toHaveCount(7);
    // At the top: the first is level with its paragraph, the two under it just clear it.
    await beside(page, 1, 1, 1);
    const cards = [1, 2, 3].map((n) => page.locator(`[data-doc-margin] [data-doc-comment='${n}']`));
    for (const [a, b] of [
      [cards[0]!, cards[1]!],
      [cards[1]!, cards[2]!],
    ]) {
      const [ra, rb] = [await a.boundingBox(), await b.boundingBox()];
      expect(rb!.y).toBeGreaterThanOrEqual(ra!.y + ra!.height);
    }
    // Reading on to the third paragraph: its comment comes level with it, the two above make room upward.
    await para(page, 1, 3).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await beside(page, 3, 1, 3);
    // The middle, then the end: each comment comes level with its passage.
    await para(page, 6, 3).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await beside(page, 4, 6, 3);
    // At the very end, the last two make room inside the margin, which ends where the Doc does: no overscroll.
    await para(page, SECTIONS, 5).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await beside(page, 5, SECTIONS, 2);
    const [doc, margin, last] = [await page.locator(".doc-commented-doc").boundingBox(), await page.locator("[data-doc-margin]").boundingBox(), await page.locator("[data-doc-comment='7']").boundingBox()];
    expect(margin!.y + margin!.height).toBeLessThanOrEqual(doc!.y + doc!.height + 1);
    expect(last!.y + last!.height).toBeLessThanOrEqual(margin!.y + margin!.height + 1);
    await expect(page.locator("[data-doc-comment='7']")).toBeInViewport();
    // Choosing the first comment brings its passage back into view, beside it.
    await page.locator("[data-doc-comment='3']").evaluate((el) => (el as HTMLElement).click());
    await expect(page.locator("[data-doc-comment='3']")).toHaveAttribute("data-chosen", "");
    await beside(page, 3, 1, 3);
    // And a click on a commented paragraph chooses its comment, beside it, with no box.
    await para(page, 1, 2).click();
    await expect(page.locator("[data-doc-comment='2']")).toHaveAttribute("data-chosen", "");
    await expect(page.locator("[data-doc-comment-box]")).toHaveCount(0);
    await beside(page, 2, 1, 2);
  });
}

test("on a phone's width, a commented paragraph brings its comment into view in the list, and its quote brings the passage back", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await answers(page, "Docs Agent", longDoc(SECTIONS), many());
  await embed(page, 390);
  const list = page.locator("[data-doc-comment-list]");
  await expect(list).toContainText("Comments (7)");
  const card = list.locator("[data-doc-comment='4']");
  await expect(card).not.toBeInViewport();
  await para(page, 6, 3).click();
  await expect(card).toHaveAttribute("data-chosen", "");
  await expect(card).toBeInViewport();
  await expect(page.locator("[data-doc-comment-sheet]")).toHaveCount(0);
  await card.locator(".doc-comment-quote").click();
  await expect(para(page, 6, 3)).toBeInViewport();
});
