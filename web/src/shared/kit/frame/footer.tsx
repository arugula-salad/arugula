// The footer (Lift 3, #1479): the place's name, this screen's keys as
// chips (the table's, shared/keys.ts, at most five), how many agents are
// running and `?` for the rest. Nothing else: what needs you is the rail's
// Inbox, and a pane's tips are its own. In a work section it is the keybar
// (One layout, P5 and P7, Arugula #2468): the zoom ladder's keys for where
// focus is come first.

import type { ComponentChildren } from "preact";
import { bindings, hintOf, keyHint, subscribeKeys } from "../../keys";
import { useSubscribe } from "../../ui/hooks";
import { Kbd } from "../kbd";
import { StateMark } from "../state-mark";
import { openKeys } from "./keys-sheet";
import "../kit.css";

/** The keys to show now, at most five: the ladder's where they hold, in
 * their order (in, along, out), then the screen's, added last, first. */
function useChips() {
  useSubscribe(subscribeKeys);
  const shown = bindings().filter((b) => b.chip && hintOf(b) && (!b.bar || b.bar()));
  return [...shown.filter((b) => b.bar), ...shown.filter((b) => !b.bar).reverse()].slice(0, 5);
}

function Chips() {
  const chips = useChips();
  return (
    <span class="k-foot-keys" aria-label="Shortcuts">
      {chips.map((b) => (
        <span key={b.id} class="k-foot-key" data-chip={b.id} data-key-chip>
          <Kbd keys={hintOf(b)!} /> {b.chip}
        </span>
      ))}
    </span>
  );
}

function AllKeys() {
  const all = keyHint("keys");
  return all ? (
    <button type="button" class="k-foot-key" data-open-keys data-key-chip onClick={openKeys}>
      <Kbd keys={all} /> shortcuts
    </button>
  ) : null;
}

/** `running`: how many agents are, where the page knows; `extra`, the
 * place's own toggles (a machine's Activity) before them. */
export function Footer({ place, running, extra }: { place: string; running?: number; extra?: ComponentChildren }) {
  return (
    <footer class="k-foot" data-status-footer>
      <span class="k-foot-place">{place}</span>
      <Chips />
      {extra}
      {!!running && (
        <span class="k-foot-key" data-footer-running={running}>
          <StateMark state="working" word={`${running} running`} />
        </span>
      )}
      <AllKeys />
    </footer>
  );
}

/** A work section's keybar (./work-frame): the footer's keys, at the
 * frame's foot, where the page has no footer of its own. */
export function Keybar() {
  return (
    <footer class="k-foot" data-keybar>
      <Chips />
      <AllKeys />
    </footer>
  );
}
