/** Whether there's a keyboard to press a key chip's key on (Arugula #1681).
 * A touch-only device (a phone, a tablet without a trackpad) starts
 * without one: the root gets `data-keys="hidden"`, and style.css hides
 * every `[data-key-chip]` under it. The first key from a hardware keyboard
 * (an iPad's) brings them back for the session, as does a fine pointer
 * turning up. A computer shows them from the start. No imports: the Doc
 * share page may import this (doc-link.spec.ts). */

const TOUCH_ONLY = "(hover: none) and (pointer: coarse)";
const FINE = "(any-pointer: fine)";

/** Keys an on-screen keyboard doesn't send. */
const HARDWARE_ONLY = new Set(["Escape", "Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "F1"]);

function typing(t: EventTarget | null): boolean {
  if (!(t instanceof HTMLElement)) return false;
  if (t.isContentEditable) return true;
  if (t instanceof HTMLTextAreaElement) return true;
  return t instanceof HTMLInputElement && !["button", "checkbox", "radio", "range", "submit", "reset", "file", "color"].includes(t.type);
}

/** Whether a keydown came from a hardware keyboard. In a text field it may
 * be the on-screen keyboard's, so only a modifier or a key that keyboard
 * hasn't counts there. */
export function hardwareKey(e: KeyboardEvent): boolean {
  if (!e.isTrusted || e.isComposing || e.keyCode === 229 || e.key === "Unidentified") return false;
  if (!typing(e.target)) return true;
  return e.metaKey || e.ctrlKey || e.altKey || HARDWARE_ONLY.has(e.key);
}

/** Start the signal on this page's root. Once per page. */
export function watchKeyboard(root: HTMLElement = document.documentElement): void {
  if (typeof matchMedia !== "function") return;
  const fine = matchMedia(FINE);
  if (!matchMedia(TOUCH_ONLY).matches || fine.matches) return;
  root.dataset.keys = "hidden";
  const show = () => {
    delete root.dataset.keys;
    removeEventListener("keydown", onKey, true);
    fine.removeEventListener?.("change", onFine);
  };
  const onKey = (e: KeyboardEvent) => hardwareKey(e) && show();
  const onFine = () => fine.matches && show();
  addEventListener("keydown", onKey, true);
  fine.addEventListener?.("change", onFine);
}
