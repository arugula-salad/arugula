// #1589: Machines says when an agent opened a pane. Claude Code (here, its
// requests by hand over /mcp, as the terminal it runs in) opens two Docs and a
// terminal beside its pane: each header says "agent", and the tab's toolbar
// says "changed by agent · Reset" for the Docs. A Doc the person moves is
// theirs; Reset closes the other and leaves the terminal, which is live.

import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { active, closeContexts, panes, reset } from "./helpers";

test.afterAll(closeContexts);
test.use({ viewport: { width: 1440, height: 900 } });

/** One MCP session over Streamable HTTP (mcp.spec.ts's), from `pane`. */
async function mcp(request: APIRequestContext, name: string, pane: number) {
  const base = { "Content-Type": "application/json", Accept: "application/json, text/event-stream", "x-arugula-pane": String(pane) };
  const messages = (body: string) =>
    body
      .split("\n\n")
      .map((e) => e.split("\n").filter((l) => l.startsWith("data:")).map((l) => l.slice(5).trim()).join(""))
      .filter((d) => d)
      .map((d) => JSON.parse(d));
  const init = await request.post("/mcp", {
    headers: base,
    data: { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name, version: "1" } } },
  });
  expect(init.status()).toBe(200);
  const session = init.headers()["mcp-session-id"];
  const headers = { ...base, "Mcp-Session-Id": session, "MCP-Protocol-Version": "2025-06-18" };
  await request.post("/mcp", { headers, data: { jsonrpc: "2.0", method: "notifications/initialized" } });
  let id = 2;
  return async (tool: string, args: object) => {
    const res = await request.post("/mcp", {
      headers,
      data: { jsonrpc: "2.0", id: ++id, method: "tools/call", params: { name: tool, arguments: args } },
      timeout: 30_000,
    });
    const answer = messages(await res.text()).find((m) => m.id === id);
    expect(answer?.result?.isError, JSON.stringify(answer)).toBeFalsy();
    return answer.result.structuredContent;
  };
}

const touched = (page: Page, pane: number) => page.evaluate((p) => window.__arugula.client.info(p)?.touched ?? false, pane);

test("an agent's panes say so, a moved one is the person's, and Reset closes the rest but its terminal", async ({ page, request }) => {
  await reset(page);
  const mine = await active(page);
  const call = await mcp(request, "claude-code", mine);
  const first: number = (await call("doc", { kind: "new", title: "Plan", sections: [{ heading: "Goals", intent: "what" }] })).block;
  const second: number = (await call("doc", { kind: "new", title: "Notes", sections: [{ heading: "Log", intent: "what" }] })).block;
  const term: number = (await call("run", { command: "sleep 600", split: "self" })).pane;
  await expect.poll(() => panes(page)).toEqual(expect.arrayContaining([mine, first, second, term]));

  // Each of the agent's headers says so; the person's own says nothing.
  for (const p of [first, second, term]) {
    await expect(page.locator(`[data-pane-header="${p}"] [data-pane-opened-by]`)).toHaveText("agent");
    await expect(page.locator(`[data-pane-header="${p}"] [data-pane-opened-by]`)).toHaveAttribute("data-pane-opened-by", String(mine));
  }
  await expect(page.locator(`[data-pane-header="${mine}"] [data-pane-opened-by]`)).toHaveCount(0);

  // The toolbar counts the two Docs, not the terminal.
  const changed = page.locator("[data-pane-toolbar] [data-machines-changed]");
  await expect(changed).toHaveText("changed by agent · Reset");
  await expect(changed).toHaveAttribute("data-machines-changed", "2");

  // The person moves the first Doc: it's theirs now.
  await page.evaluate(([pane, target]) => window.__arugula.client.intent({ op: "move_pane", pane, target, edge: "left" }), [first, mine] as const);
  await expect.poll(() => touched(page, first)).toBe(true);
  expect(await touched(page, second)).toBe(false);
  await expect(changed).toHaveAttribute("data-machines-changed", "1");
  // Still the agent's, by who opened it.
  await expect(page.locator(`[data-pane-header="${first}"] [data-pane-opened-by]`)).toHaveText("agent");

  // Reset closes the untouched Doc alone: the moved one and the terminal stay.
  await changed.locator("[data-machines-reset]").click();
  await expect.poll(() => panes(page)).not.toContain(second);
  expect(await panes(page)).toEqual(expect.arrayContaining([mine, first, term]));
  await expect(changed).toHaveCount(0);
});
