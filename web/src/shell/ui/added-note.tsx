// A machine added without asking (Arugula #2160): the person signed in
// from its join link, with no team to pick, so the join's dialog is gone.
// One line says what happened, where the page puts its notes, until it's
// put away. Teams aren't mentioned: they're in Settings for whoever wants
// them.

import { useSubscribe } from "../../shared/ui/hooks";
import { CloseIcon, IconButton } from "../../shared/ui/icons";

let added: string | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

/** Say that the machine `name` is on the account now. */
export function noteAdded(name: string) {
  added = name;
  changed();
}

export function AddedNote() {
  useSubscribe((fn) => {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  });
  if (!added) return null;
  const dismiss = () => {
    added = null;
    changed();
  };
  return (
    <div class="ws-stale maintenance-note control-moving" role="status" data-added-note={added}>
      <span>
        <b>{added}</b> is on your account now: open it from any browser or phone you sign in on.
      </span>
      <IconButton label="Dismiss" class="link small control-moving-dismiss" data-added-note-dismiss onClick={dismiss}>
        <CloseIcon size="sm" />
      </IconButton>
    </div>
  );
}
