// Arugula #1598: the Start-an-agent dialog's "Another ACP agent…" offers
// the ACP agents set up in Settings by name, and picking one fills its
// command. The free-text command stays for a person's own start.

import { expect, test } from "@playwright/test";
import { menu, paneEl, panes, reset } from "./helpers";

test("Another ACP agent… offers the machine's named ones, and picking one fills its command", async ({ page }) => {
  await reset(page);
  await page.evaluate(() => window.__arugula.client.request("POST", "/api/agents/acp", { name: "gemini", command: "gemini --acp" }));
  const [term] = await panes(page);
  await menu(page, paneEl(page, term), "Start an agent…");
  const dialog = page.getByRole("dialog", { name: "Start an agent" });
  // Only for an ACP agent.
  await expect(dialog.locator("select[name=acp-named]")).toHaveCount(0);
  await dialog.locator("select[name=agent]").selectOption("acp");
  const named = dialog.locator("select[name=acp-named]");
  await expect(named.locator("option")).toHaveText(["Type a command", "gemini"]);
  await named.selectOption("gemini");
  await expect(dialog.locator("input[name=acp]")).toHaveValue("gemini --acp");
  // The command stays free text: typing another says no named agent.
  await dialog.locator("input[name=acp]").fill("other --acp");
  await expect(named).toHaveValue("");
  await page.evaluate(() => window.__arugula.client.request("DELETE", "/api/agents/acp/gemini"));
});
