// The Inbox (Lift 6d, #1486; v6 §2.6, shot 7): everything for you across
// your projects, grouped by project, as the server lists it (`GET
// /api/inbox`, One Inbox #1433). The project you're in comes first, then
// the rest as the rail has them; one with nothing says so on its line.
// What's in no project (a DM) comes last. In each: what you decide (asks,
// permissions, approvals; then to-dos), then what names you (a review
// asked, a mention), then chat, then alerts (checks failed on your PR). A
// teammate's asks fold into one line ("2 asks for Jake ›").
//
// Every row is the Inbox's (./needs): it expands and answers in place, and
// `↵` goes to its place, in whatever project, through the back stack, so
// `esc` comes back here. What isn't an ask can be dismissed. The rail's
// Inbox badge is the server's `count`; each project's line is its
// `by_project`, the same as its mark on the rail. Drafts waiting for you to
// send (M170), which the server doesn't list, follow as they were.
//
// On a computer it's a work section (One layout, Arugula #2467): the asks
// are the list beside it, grouped by project, and a click there opens one
// in the thing, as `j` `k` do; with one open, the thing shows it alone (its
// rows stay drawn, so the keys, answers and receipts work as before), and
// with none, all of them. A phone keeps the one list.
//
// Beside it, the work sections' agent column (#1528; Arugula #2465): moving
// through the rows peeks each one's asker there (its pane's session, or the
// chief of staff of its project), so an ask answers in either place, and
// answered in one it's gone from both (the row reads the server's list; the
// panel, the machine's pane or the room's card).

import { useRef, useState } from "preact/hooks";
import type { InboxItem } from "../shared/proto";
import { Avatar } from "../shared/kit/avatar";
import { Button } from "../shared/kit/button";
import { NeedList } from "../shared/kit/need-row";
import { Row } from "../shared/kit/row";
import { AgentColumn, WorkFrame } from "../shared/kit/work-frame";
import { CHIEF_KEY, panelKey, type PanelTarget } from "../shared/kit/panel-key";
import { useArrivals } from "../shared/kit/news";
import { Surface } from "../shared/kit/surface";
import { Shapes } from "../shared/ui/block-states";
import { useMid, usePhone, useSubscribe } from "../shared/ui/hooks";
import type { Fleet } from "../shell/fleet";
import { currentProject, onCurrentProject } from "../platform/current-project";
import { DraftList, useMyDrafts } from "../platform/drafts";
import { asksFor, byTeammate, forTeammate, memberName, useInbox } from "../platform/inbox";
import { owners } from "../platform/owners";
import { session } from "../platform/session";
import { toast } from "../platform/toast";
import { ALERTS, askerOf, opens, paneOfItem, paneTarget, reviews, useNeeds, whereOf } from "./needs";
import { WorkList } from "../shared/kit/work-list";
import type { Sibling } from "../shared/kit/siblings";
import { follow } from "../platform/router";
import "./inbox.css";

/** What an Inbox row offers besides its answers: Open, and Dismiss for what isn't an ask (an ask is answered). Shared with the Inbox pane (./inbox-pane.tsx). */
export const rowExtra = (needs: ReturnType<typeof useNeeds>) => (i: InboxItem) => (
  <>
    {opens(i) && (
      <Button keys="↵" onClick={() => needs.open(i)}>
        Open
      </Button>
    )}
    {reviews(i) && (
      <a class="k-button is-plain" href={i.subject.url} target="_blank" rel="noopener" data-inbox-github={i.id}>
        On GitHub
      </a>
    )}
    {i.group !== "decide" && (
      <Button data-inbox-done={i.id} disabled={needs.busy === i.id} onClick={() => void needs.dismiss(i)}>
        Dismiss
      </Button>
    )}
  </>
);

/** The Inbox's one quiet note: a review asked of a GitHub team isn't listed (#1650). Shared with the Inbox pane. */
export const TeamNote = () => (
  <p class="m-meta inbox-team-note" data-inbox-team-note>
    Review requests sent to a team aren't listed yet.
  </p>
);

/** Where an item goes in its project: decisions, to-dos, what names you, chat, alerts. */
export function rank(i: InboxItem): number {
  if (ALERTS.has(i.kind)) return 4;
  if (i.group === "decide") return i.kind === "todo" ? 1 : 0;
  return i.group === "named" ? 2 : 3;
}

/** The projects' order: the one you're in, then the rail's. */
function projectOrder(): { id: string; name: string }[] {
  const all = owners(session.projects).flatMap((o) => o.projects);
  const here = currentProject();
  return [...all.filter((p) => p.id === here), ...all.filter((p) => p.id !== here)];
}

export function InboxPlace({ fleet }: { fleet: Fleet | null }) {
  useSubscribe((fn) => session.subscribe(fn));
  useSubscribe(onCurrentProject);
  useSubscribe((fn) => fleet?.subscribe(fn) ?? (() => {}), [fleet]);
  const { inbox, error } = useInbox();
  // An item that comes in once it's read slides in (kit/news.ts).
  const list = useRef<HTMLElement>(null);
  useArrivals(list, "[data-need-item]", "data-need-item", { ready: !!inbox });
  const drafts = useMyDrafts();
  const me = session.me?.account;
  // One column, the panel under the list, on a phone and at mid widths (#1618).
  const phone = useMid() || usePhone();
  // What the panel shows: the project of the row the keys are on (else the
  // one you're in), its asker's tab, and the tab in front (none: the chief of staff).
  const [peeked, setPeeked] = useState<{ project?: string; target?: PanelTarget; current?: string }>({});
  const peek = (i: InboxItem) => {
    // A to-do's asker too, its block's pane or, ended, its transcript read only (as the Overview's panel peeked it before its column was the chief of staff's alone, Arugula #2475).
    const asker = fleet ? askerOf(fleet, i) : {};
    const pane = (fleet && paneOfItem(fleet, i)) ?? asker.pane;
    const target = fleet && pane ? paneTarget(fleet, pane, "agent") : asker.target;
    setPeeked((was) => {
      // Another project's asker: its own panel; this one's: a tab beside the last.
      const project = i.subject.project ?? was.project;
      const kept = project === was.project ? was.target : undefined;
      return target ? { project, target, current: panelKey(target) } : { project, target: kept, current: undefined };
    });
  };
  const needs = useNeeds({ me, fleet, toast, peek, goes: true });
  const [unfolded, setUnfolded] = useState<ReadonlySet<string>>(new Set());

  const live = (inbox?.items ?? []).filter((i) => i.group !== "ready" && !i.done_at);
  const all = needs.kept(live).sort((a, b) => rank(a) - rank(b));
  const projects = projectOrder();
  const known = new Set(projects.map((p) => p.id));
  // A project the list names that the reader's list doesn't (yet): by its id.
  const strays = [...new Set(all.flatMap((i) => (i.subject.project && !known.has(i.subject.project) ? [i.subject.project] : [])))].map((id) => ({ id, name: id }));
  const groups = [...projects, ...strays].map((p) => ({ ...p, items: all.filter((i) => i.subject.project === p.id) }));
  const loose = all.filter((i) => !i.subject.project);
  if (loose.length) groups.push({ id: "", name: "Not in a project", items: loose });

  // The rows the keys move through, as drawn: each project's own, then its unfolded teammates'.
  const shown = groups.map((g) => {
    const mine = g.items.filter((i) => !forTeammate(i, me));
    const theirs = byTeammate(g.items, me);
    return { ...g, mine, theirs };
  });
  needs.order(shown.flatMap((g) => [...g.mine, ...g.theirs.flatMap(([who, list]) => (unfolded.has(`${g.id} ${who}`) ? list : []))]));

  const extra = rowExtra(needs);
  // The list beside it: each project's asks under its name, a teammate's saying whom it's for.
  const open = (i: InboxItem) => (e: MouseEvent) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    e.preventDefault();
    const who = forTeammate(i, me) && i.for;
    if (who) setUnfolded((s) => new Set([...s, `${i.subject.project ?? ""} ${who}`]));
    needs.show(i.id);
    peek(i);
  };
  const siblings: Sibling[] = shown.flatMap((g) =>
    [...g.mine, ...g.theirs.flatMap(([, list]) => list)].map((i) => ({
      key: i.id,
      title: i.title,
      href: whereOf(i) || "/inbox",
      group: g.name,
      meta: forTeammate(i, me) && i.for ? [`for ${memberName(i.for)}`] : i.from.name ? [i.from.name] : undefined,
      need: i.group === "decide" && !forTeammate(i, me),
      onOpen: open(i),
    })),
  );
  const opened = needs.opened && all.some((i) => i.id === needs.opened) ? needs.opened : null;

  const by = inbox?.by_project ?? {};
  const mineDrafts = drafts.drafts ?? [];
  const here = currentProject();
  const panelProject = peeked.project ?? (here && known.has(here) ? here : projects[0]?.id);
  // Whoever asked the row the keys are on is in charge; none, the chief of staff.
  const panel = panelProject ? (
    <AgentColumn
      key={panelProject}
      data-inbox-side
      project={panelProject}
      charge={peeked.target}
      current={peeked.current ?? CHIEF_KEY}
      onPick={(k) => setPeeked((was) => ({ ...was, current: k === CHIEF_KEY ? undefined : k }))}
      onClose={() => setPeeked((was) => ({ project: was.project }))}
    />
  ) : null;
  return (
    // At mid widths ✦ folds, not the list of asks (P11; Aaron, round 5).
    <WorkFrame class={phone ? "inbox-page phone" : "inbox-page"} keepOpen list={phone ? undefined : <WorkList keepOpen label="Inbox" items={inbox ? siblings : null} current={opened ?? needs.selected ?? undefined} empty="Nothing wants you" go={follow} data-work-list-of="inbox" />} agent={panel}>
      <section ref={list} class="inbox" aria-label="Inbox" data-platform-inbox data-inbox-count={inbox?.count ?? 0} data-inbox-open={phone ? undefined : (opened ?? undefined)}>
        {error && <p class="control-error">{error}</p>}
        {inbox === null && !error && <p class="dim">Loading…</p>}
        {inbox !== null && (
          <Surface kind="section" as="section" class="inbox-list">
            {/* In the section, not flush against the page's edge (#1550 audit, I2). */}
            {all.length === 0 && (
              <p class="inbox-quiet" data-inbox-empty>
                <Shapes />
                Nothing wants you right now.
              </p>
            )}
            {shown.map((g) => {
              const n = g.id ? (by[g.id] ?? 0) : 0;
              return (
                <div key={g.id} class="inbox-project" data-inbox-project={g.id || "none"}>
                  <header class="inbox-head">
                    <Avatar name={g.name} />
                    <h2>{g.name}</h2>
                    {g.items.length === 0 ? (
                      <span class="m-meta">nothing for you</span>
                    ) : (
                      <span class="m-meta" data-inbox-project-count={n}>
                        {n || ""}
                      </span>
                    )}
                  </header>
                  {g.mine.length > 0 && <NeedList label={g.name}>{g.mine.map((i) => needs.row(i, extra))}</NeedList>}
                  {g.theirs.map(([who, list]) => {
                    const key = `${g.id} ${who}`;
                    return (
                      <div key={key} data-inbox-for={who}>
                        <Row label="" title={asksFor(list.length, memberName(who))} open={unfolded.has(key)} onClick={() => setUnfolded((s) => (s.has(key) ? new Set([...s].filter((x) => x !== key)) : new Set([...s, key])))}>
                          <NeedList label={`For ${memberName(who)}`}>{list.map((i) => needs.row(i, extra))}</NeedList>
                        </Row>
                      </div>
                    );
                  })}
                </div>
              );
            })}
            {/* In the card with its rows, as the Inbox pane's (#1719, Arugula #1735). */}
            <TeamNote />
          </Surface>
        )}
        {/* Only when there are some: a read that fails says nothing here. */}
        {mineDrafts.length > 0 && (
          <Surface kind="section" as="section" class="inbox-list" data-inbox-group="draft">
            <header class="inbox-head">
              <h2>Drafts waiting for you</h2>
              <span class="m-meta">{mineDrafts.length}</span>
            </header>
            <DraftList drafts={mineDrafts} nameOf={() => "you"} onChange={() => void drafts.reload()} />
          </Surface>
        )}
      </section>
    </WorkFrame>
  );
}
