// The Inbox as a pane of a place (Arugula #1648): the Overview's or a
// board's `inbox` pane, whose `ref` is a filter (shared/inbox-filter.ts).
// Its rows are the Inbox's (./needs, as ./inbox.tsx draws them), from the
// one Inbox read the page keeps (platform/inbox.ts), so an answer or a
// dismissal shows here and in the Inbox, and it's live as the Inbox is.
// The header says the filter as chips: a reason toggles, a project or repo
// comes off; the change is the pane's `ref` (`setFilter`).

import type { InboxItem } from "../shared/proto";
import { NeedList } from "../shared/kit/need-row";
import { Surface } from "../shared/kit/surface";
import { useSubscribe } from "../shared/ui/hooks";
import { ObjectChip } from "../shared/ui/state-chip";
import { filterRef, filterWords, matchesFilter, parseFilter, REASONS, toggled } from "../shared/inbox-filter";
import type { Fleet } from "../shell/fleet";
import { forTeammate, useInbox } from "../platform/inbox";
import { owners } from "../platform/owners";
import { session } from "../platform/session";
import { toast } from "../platform/toast";
import { rank, rowExtra, TeamNote } from "./inbox";
import { useNeeds } from "./needs";
import "./inbox.css";

/** A project's name, as the rail has it, else its id. */
const projectName = (id: string) => owners(session.projects).flatMap((o) => o.projects).find((p) => p.id === id)?.name ?? id;

export function InboxPane({ fleet, filter, setFilter }: { fleet: Fleet | null; filter: string; setFilter: (ref: string) => void }) {
  useSubscribe((fn) => session.subscribe(fn));
  useSubscribe((fn) => fleet?.subscribe(fn) ?? (() => {}), [fleet]);
  const { inbox, error } = useInbox();
  const me = session.me?.account;
  const needs = useNeeds({ me, fleet, toast, keyed: false });
  const f = parseFilter(filter);
  const mine = (inbox?.items ?? []).filter((i) => i.group !== "ready" && !forTeammate(i, me) && matchesFilter(f, i));
  const rows = needs.kept(mine).sort((a, b) => rank(a) - rank(b));
  needs.order(rows);
  const set = (next: typeof f) => setFilter(filterRef(next));
  const extra = rowExtra(needs);
  return (
    <section class="inbox-pane" aria-label="Inbox" data-inbox-pane data-inbox-filter={filterRef(f)} data-inbox-count={rows.length}>
      <header class="inbox-pane-filter" data-inbox-chips>
        {REASONS.map((r) => {
          const on = f.reasons.includes(r.word);
          return (
            <ObjectChip key={r.word} pressed={on} title={on ? `Stop filtering by ${r.label.toLowerCase()}` : `Only ${r.label.toLowerCase()}`} data-inbox-reason={r.word} onClick={() => set(toggled(f, r.word))}>
              {r.label}
            </ObjectChip>
          );
        })}
        {f.projects.map((p) => (
          <ObjectChip key={p} data-inbox-project-chip={p} removeLabel={`Remove project ${projectName(p)}`} onRemove={() => set({ ...f, projects: f.projects.filter((x) => x !== p) })}>
            {projectName(p)}
          </ObjectChip>
        ))}
        {f.repos.map((r) => (
          <ObjectChip key={r} data-inbox-repo-chip={r} removeLabel={`Remove repo ${r}`} onRemove={() => set({ ...f, repos: f.repos.filter((x) => x !== r) })}>
            {r}
          </ObjectChip>
        ))}
      </header>
      {error && <p class="control-error">{error}</p>}
      {inbox === null && !error && <p class="dim">Loading…</p>}
      {inbox !== null && (
        <Surface kind="section" as="section" class="inbox-list">
          {rows.length === 0 ? (
            <p class="inbox-quiet" data-inbox-empty>
              Nothing waiting{filterWords(f) && ` · ${filterWords(f)}`}
            </p>
          ) : (
            <NeedList label="Inbox">{rows.map((i: InboxItem) => needs.row(i, extra))}</NeedList>
          )}
          {(!f.reasons.length || f.reasons.includes("review_requested")) && <TeamNote />}
        </Surface>
      )}
    </section>
  );
}
