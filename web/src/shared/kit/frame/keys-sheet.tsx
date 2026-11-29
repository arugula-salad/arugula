// The `?` card (Lift 3, #1479; Arugula #1534): one screen, the core (the
// first hour's keys) and then this page's, in three columns, drawn from the
// one table (shared/keys.ts), so a binding can't be missing from it. `?`
// opens and closes it; so does the footer's `?`. It also has Esc leave a
// field (leave-field.ts), on every page that has the sheet.

import { control } from "../../controls";
import { bindings, GROUPS, hintOf, subscribeKeys, useBinding } from "../../keys";
import { useSubscribe } from "../../ui/hooks";
import { Kbd } from "../kbd";
import { useLeaveField } from "./leave-field";
import { Sheet } from "../sheet";
import "../kit.css";

let open = false;
const listeners = new Set<() => void>();
const set = (to: boolean) => {
  open = to;
  listeners.forEach((fn) => fn());
};

/** Open the sheet (the footer's `?`). */
export const openKeys = () => set(true);

/** The sheet, and its key; once per page. */
export function KeysSheetLayer() {
  useSubscribe((fn) => {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  });
  useSubscribe(subscribeKeys);
  useBinding({ ...control("keys"), run: () => set(!open) }, []);
  useLeaveField();
  if (!open) return null;
  const all = bindings();
  const groups = [{ id: "core", label: "The core" }, ...GROUPS];
  return (
    <Sheet title="Keyboard shortcuts" onClose={() => set(false)}>
      <div class="k-keys" data-keys-sheet>
        {groups.map((g) => {
          const list = all.filter((b) => (b.core ? "core" : (b.group ?? "screen")) === g.id);
          return list.length ? (
            <section key={g.id} class="k-keys-group" aria-label={g.label}>
              <h3 class="m-meta">{g.label}</h3>
              {list.map((b) => (
                <p key={b.id} class="k-keys-one" data-binding={b.id}>
                  <span class="k-keys-chord">
                    <Kbd keys={hintOf(b) ?? ""} />
                  </span>
                  {b.label}
                </p>
              ))}
            </section>
          ) : null;
        })}
      </div>
    </Sheet>
  );
}
