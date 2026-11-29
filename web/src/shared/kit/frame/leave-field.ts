// Esc leaves a field (Arugula #1615): in a composer, a search box or an
// inline edit, Escape's last use is to step out of it, so the next key is
// the table's (`g a`, `j`, `?`) without a click. Last: a popover on the
// field, a sheet or a dialog, and the page's own Escapes (a thread's, a
// room's read-it-all) have had it first, and a terminal keeps its own. The
// text stays; the keys go to the field's pane, room or thread, not the top
// of the page.

import { control } from "../../controls";
import { typingIn, useBinding } from "../../keys";
import { escapeTaken } from "../../ui/menu";
import { dialogUp } from "../../ui/modal";
import { useEffect } from "preact/hooks";

/** Where the keys go: the nearest place holding the field that takes
 * focus, else its pane, room or thread (focusable while it has them). */
const HOME = "[tabindex], [data-work], aside, section, main";

/** Popovers on a field that take Escape themselves (shared/kit/panel.tsx's). */
const POPOVER = "[data-react-menu], [data-msg-menu], [data-emoji-picker], .mention-pick, .mention-pop, .menu, .prompt, [role=menu]";

/** Escape in a field, once nothing else took it: leave the field. Whether
 * it did. */
export function leaveField(e: KeyboardEvent): boolean {
  if (e.key !== "Escape" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.isComposing || e.defaultPrevented || escapeTaken(e)) return false;
  const field = document.activeElement;
  if (!(field instanceof HTMLElement) || !typingIn(field) || field.closest(".xterm, [data-keys-own], dialog, [role=dialog], [role=alertdialog]")) return false;
  if (dialogUp() || field.getAttribute("aria-expanded") === "true" || document.querySelector(POPOVER)) return false;
  // Taken: not a step back too, nor the desktop app's full screen (#380).
  e.preventDefault();
  const home = field.parentElement?.closest<HTMLElement>(HOME);
  if (!home) {
    field.blur();
    return true;
  }
  if (!home.hasAttribute("tabindex")) {
    home.tabIndex = -1;
    home.addEventListener("blur", () => home.removeAttribute("tabindex"), { once: true });
  }
  home.focus({ preventScroll: true, focusVisible: false } as FocusOptions);
  return true;
}

/** Leave a field on Escape, and list it for `?`; once per page. */
export function useLeaveField() {
  // After every other listener: the window's, as the key bubbles out.
  useEffect(() => {
    const key = (e: KeyboardEvent) => void leaveField(e);
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);
  // Listed only: leaveField runs it, not the table (whose listener is first).
  useBinding({ ...control("field.leave"), when: () => false, run: () => {} }, []);
}
