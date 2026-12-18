// Arugula #2392: an agent block's MCP servers that need a sign-in, as a strip
// under its bar: "needs auth · Sign in". Sign in opens the server's sign-in
// page in the browser and the strip goes once it's signed in; asked while
// the agent works, it waits for the turn; a claude.ai connector links to
// claude.ai. The agent is the scripted fake ACP server, which plays Claude
// Code's init and claude-agent-acp's OAuth link, so nothing here costs
// anything or signs in anywhere.

import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { paneEl, panes, reset } from "./helpers";
import type { PaneId } from "../src/shared/proto";

const fake = fileURLToPath(new URL("../../crates/daemon/tests/fake_acp.py", import.meta.url));

/** A Claude agent block on the fake server, in `dir`, whose Claude Code
 * settings (`.claude.json`) are there too; shown. */
async function agent(page: Page, dir: string, prompt: string): Promise<PaneId> {
  const [term] = await panes(page);
  const id = await page.evaluate(
    async ({ fake, dir, prompt, term }) => {
      const c = window.__arugula.client;
      const config = { agent: "claude", command: ["python3", fake], cwd: dir, claude_config_dir: dir, prompt };
      const res = await fetch(`${c.base}/api/blocks`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ type: "agent", config, split: term }),
      });
      return (await res.json()).block as number;
    },
    { fake, dir, prompt, term },
  );
  await expect.poll(() => panes(page)).toContain(id);
  await page.evaluate((id) => window.__arugula.client.setActive(id), id);
  return id;
}

test("an MCP server that needs a sign-in is signed in from the block's strip", async ({ page }) => {
  // Names of this run's own: the fake keeps who's signed in for its run.
  const tag = Math.random().toString(36).slice(2, 8);
  const [now, later] = [`vanta-${tag}`, `linear-${tag}`];
  const dir = mkdtempSync(join(tmpdir(), "arugula-e2e-mcp-auth-"));
  try {
    const servers = Object.fromEntries([now, later].map((n) => [n, { type: "http", url: `https://mcp.example/${n}` }]));
    writeFileSync(join(dir, ".claude.json"), JSON.stringify({ mcpServers: servers }));
    const needs = [{ name: now, source: "user" }, { name: later, source: "user" }, { name: "claude.ai Gmail", source: "claudeai" }];
    writeFileSync(join(dir, "fake-needs-auth"), JSON.stringify(needs));

    await reset(page);
    const id = await agent(page, dir, "hello");
    const block = paneEl(page, id);
    const strip = block.locator("[data-mcp-auth]");
    const row = (name: string) => strip.locator(`[data-mcp-server="${name}"]`);
    await expect(row(now)).toContainText(`${now} needs auth · Sign in`);
    // A claude.ai connector signs in on claude.ai.
    await expect(row("claude.ai Gmail").getByRole("link", { name: "Sign in on claude.ai" })).toHaveAttribute("href", "https://claude.ai/settings/connectors");
    // This page is on the agent's machine: nothing to say about where to finish.
    await expect(strip.locator("[data-mcp-elsewhere]")).toHaveCount(0);

    // Sign in: its page opens in the browser, and the server is signed in to.
    const popup = page.waitForEvent("popup");
    await row(now).getByRole("button", { name: "Sign in" }).click();
    const opened = await popup;
    expect(opened.url()).toContain(`/oauth/${now}`);
    await opened.close();
    await expect(row(now)).toHaveCount(0);
    await expect(block.locator(".agent-note", { hasText: `Signed in to ${now}` })).toBeVisible();
    // Its page was the strip's, never a card of its own.
    await expect(block.getByRole("dialog", { name: `Authenticate with MCP server ${now}` })).toHaveCount(0);

    // Asked while the agent works, it waits for the turn to end.
    const composer = block.locator(".agent-composer textarea");
    await composer.fill("slow");
    await composer.press("Enter");
    await expect(block.locator(".agent-status")).toHaveText("Working");
    await row(later).getByRole("button", { name: "Sign in" }).click();
    await expect(row(later)).toContainText("signs in after this turn");
    // Long enough after the click that the page isn't opened unasked.
    await page.waitForTimeout(5000);
    await block.getByRole("button", { name: "Stop", exact: true }).click();
    const open = row(later).getByRole("button", { name: "Open the sign-in page" });
    await expect(open).toBeVisible();
    const second = page.waitForEvent("popup");
    await open.click();
    await (await second).close();
    await expect(row(later)).toHaveCount(0);
    await expect(row("claude.ai Gmail")).toBeVisible();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
