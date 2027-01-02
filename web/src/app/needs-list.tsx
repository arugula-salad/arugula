// Needs you, the one list (Arugula #1654; Lift 4, #1480): the project's
// Inbox, the same rows and the same count on every page that draws it (the
// Overview, a board, a Doc, Chat, Machines). Its asks, then the reviews
// asked of you (Arugula #1789), then To do (counted too), then a teammate's asks folded into one line each ("2 asks for Jake
// ›"). A page's own rows (`here`: this board's) come first under its label;
// the rest follow, never hidden. Each is the Inbox's row (./needs), answered
// in place, with its keys; what an agent put in a tab on this page (Lift 9)
// says which and opens it. Its keys are the Overview's alone (`keyed`): elsewhere `j` `k` are the page's. Alerts (checks or a run failed) aren't here:
// they're the board's and Running's, and the Inbox's. Invites to a team
// (Arugula #1830) come first, counted, on every project's list: they're the
// account's, not a project's (./team-invite-needs). Cleared to zero, the
// section wins (kit/win.ts).

import { useEffect, useRef, useState } from "preact/hooks";
import type { InboxItem } from "../shared/proto";
import type { NeedsYouProps } from "../shared/platform-api";
import { ChevronIcon } from "../shared/ui/icons";
import { NeedList } from "../shared/kit/need-row";
import { Row } from "../shared/kit/row";
import { Surface } from "../shared/kit/surface";
import { useArrivals } from "../shared/kit/news";
import { Shapes } from "../shared/ui/block-states";
import { win } from "../shared/kit/win";
import { needAge } from "../shared/needs-you";
import type { Fleet } from "../shell/fleet";
import { session as platform } from "../platform/session";
import { useSubscribe } from "../shared/ui/hooks";
import { pref, setPref, subscribeSeen } from "../shared/seen";
import { ABOVE_PREF, abovePct, aboveOf } from "../shared/kit/panel-above";
import { asksFor, byTeammate, forTeammate, memberName, useProjectInbox } from "../platform/inbox";
import { needsCount, needsOf, useNeeds, type Below } from "./needs";
import { TeamInviteNeeds, useTeamInvites } from "./team-invite-needs";
import { Chip } from "../shared/ui/state-chip";
import { NEED_KINDS, needCounts, needKindOf, needWords, type NeedKind } from "../shared/needs-kinds";

/** The rows past which the list folds ("N more ›"), so the panel keeps its room. */
const SHOWN = 5;
/** The account's pref (shared/seen.ts): Needs you over the panel minimized to its line. */
const MINIMIZED = "needs.minimized";

/** A phone's Home's card (Arugula #2113, H1): a chip a kind opens Needs you at it; boards blocked opens Boards. */
export interface NeedsCard {
  kind: (kind: NeedKind) => void;
  blocked: { n: number; open: () => void };
}

/** Needs you at one kind (a Home chip's), and its way back to them all. */
export interface NeedsOnly {
  kind: NeedKind;
  clear: () => void;
}

export function NeedsYou({ project, here, tabOf, peek, open, folded: oneLine, minimize, fleet, toast, keyed = false, card, only, below, ...data }: NeedsYouProps & { fleet: Fleet | null; toast: (text: string) => void; keyed?: boolean; card?: NeedsCard; only?: NeedsOnly | null; below?: Below } & { [d: `data-${string}`]: unknown }) {
  useSubscribe((fn) => platform.subscribe(fn));
  const me = platform.me?.account;
  const inbox = useProjectInbox(project);
  const invites = useTeamInvites();
  const [unfolded, setUnfolded] = useState<ReadonlySet<string>>(new Set());
  const [more, setMore] = useState(false);
  // Folded to its line until it's clicked open, where the page asks (a Doc's, for reading).
  const [shutHere, setShutHere] = useState(!!oneLine);
  // Over the panel, minimized or not as the person left it, on every device (Arugula #2384).
  useSubscribe(subscribeSeen);
  const kept = !!minimize && !oneLine && !card && !only;
  const shut = kept ? pref(MINIMIZED) === true : shutHere;
  const setShut = (v: boolean) => (kept ? setPref(MINIMIZED, v || null) : setShutHere(v));
  // Over the panel, at most the share of its column its divider keeps (kit/panel.tsx).
  const share = minimize ? aboveOf(pref(ABOVE_PREF)) : null;
  const most = share === null ? undefined : { maxHeight: abovePct(share) };
  const needs = useNeeds({ me, fleet, toast, peek, tabOf, keyed, refOf: here?.ref, below });
  const listed = !!open && !!inbox?.items.some((i) => i.id === open);
  // The row a link names, open and in view once the list has it.
  useEffect(() => {
    if (listed) needs.show(open!);
  }, [open, listed]);
  const { receipts, row } = needs;

  const live = needsOf(inbox?.items ?? []);
  const all = needs.kept(live).filter((i) => !only || needKindOf(i.kind) === only.kind);
  // This page's own first (stable: each keeps the list's order).
  const isHere = (i: InboxItem) => !!here?.has(i);
  const first = (l: InboxItem[]) => [...l.filter(isHere), ...l.filter((i) => !isHere(i))];
  const mine = all.filter((i) => !forTeammate(i, me));
  // Arugula #1789: the reviews asked of you are their own group, after the asks and before To do, and only there.
  const isReview = (i: InboxItem) => i.kind === "review_request";
  const asks = first(mine.filter((i) => i.kind !== "todo" && !isReview(i)));
  const toReview = first(mine.filter(isReview));
  const todos = first(mine.filter((i) => i.kind === "todo"));
  const theirs = card ? [] : byTeammate(all, me);
  // A phone's Home's card (Arugula #2113): only Next, the list's first row.
  const next = card ? [...asks, ...toReview, ...todos].slice(0, 1) : null;
  const shownAsks = next ? [] : more ? asks : asks.slice(0, Math.max(SHOWN, asks.filter(isHere).length));
  const folded = next ? 0 : asks.length - shownAsks.length;
  const reviews = next ? [] : toReview;
  const todo = next ? [] : todos;
  needs.order(shut && !open ? [] : [...(next ?? []), ...shownAsks, ...reviews, ...todo, ...theirs.flatMap(([who, list]) => (unfolded.has(who) ? list : []))]);

  const count = needsCount(live, me) + invites.length;
  // The count going from some to none, in this project, is a win; an ask
  // that comes in once it's read slides in (kit/news.ts).
  const box = useRef<HTMLDivElement>(null);
  useArrivals(box, "[data-need-item]", "data-need-item", { scope: project, ready: !!inbox });
  const was = useRef({ project, count });
  useEffect(() => {
    if (was.current.project === project && was.current.count > 0 && count === 0) win(box.current?.querySelector("section"), "needs");
    was.current = { project, count };
  }, [project, count]);
  const oldest = needAge(mine.find((i) => !receipts.has(i.id))?.since);
  const hereAsks = shownAsks.filter(isHere);
  const elsewhere = shownAsks.filter((i) => !isHere(i));
  // Folded: one line, its count and what's first (a link to an ask opens it).
  const top = mine.find((i) => !receipts.has(i.id));
  if (card) {
    const kinds = needCounts(live.filter((i) => i.counts && !forTeammate(i, me)));
    return (
      <div ref={box} class="k-needs-list" data-needs-list={project} data-home-needs>
        <Surface kind="section" as="section" aria-label="Needs you">
          <header class="k-needs-head">
            {count ? (
              <h2 class="home-need-n" data-home-need-count={count}>
                <b>{count}</b> {count === 1 ? "needs" : "need"} you
              </h2>
            ) : (
              <h2 class="home-need-n is-clear" data-home-clear>
                <b>All clear</b>
              </h2>
            )}
          </header>
          {(kinds.length > 0 || card.blocked.n > 0) && (
            <div class="home-need-kinds" data-home-kinds>
              {kinds.map(({ kind, n }) => (
                <Chip key={kind} tone={NEED_KINDS.find((k) => k.kind === kind)!.tone} onClick={() => card.kind(kind)} data-home-kind={kind}>
                  {needWords(kind, n)}
                </Chip>
              ))}
              {card.blocked.n > 0 && (
                <Chip tone="danger" onClick={card.blocked.open} data-home-kind="blocked">
                  {card.blocked.n} {card.blocked.n === 1 ? "board" : "boards"} blocked
                </Chip>
              )}
            </div>
          )}
          <TeamInviteNeeds invites={invites} toast={toast} />
          {next!.length > 0 ? (
            <>
              <p class="k-needs-sub m-meta" data-home-next>
                Next
              </p>
              <NeedList label="Next">{next!.map((i) => row(i))}</NeedList>
            </>
          ) : (
            !count && <p class="k-needs-quiet" data-needs-none>Nothing waits on you.</p>
          )}
        </Surface>
      </div>
    );
  }
  if (shut && !open)
    return (
      <div ref={box} class="k-needs-list" data-needs-list={project} data-needs-folded="" {...data}>
        <Surface kind="section" as="section" aria-label="Needs you">
          <button type="button" class="k-needs-head k-needs-fold" aria-expanded={false} data-needs-unfold onClick={() => setShut(false)}>
            <h2>Needs you</h2>
            <span class="m-meta" data-needs-count>
              {count || ""}
            </span>
            <span class="k-needs-top">{invites[0] ? `Join ${invites[0].name}` : (top?.title ?? "Nothing needs you.")}</span>
            <ChevronIcon dir="down" size="xs" />
          </button>
        </Surface>
      </div>
    );
  return (
    <div ref={box} class="k-needs-list" style={most} data-needs-list={project} {...data}>
      <Surface kind="section" as="section" aria-label="Needs you">
        <header class="k-needs-head">
          <h2>Needs you</h2>
          <span class="m-meta" data-needs-count>
            {count || ""}
          </span>
          {oldest && <span class="k-needs-end m-meta">oldest {oldest}</span>}
          {(oneLine || kept) && (
            <button type="button" class="k-needs-more" aria-expanded title={kept ? "Minimize Needs you to a line" : undefined} data-needs-fold onClick={() => setShut(true)}>
              {kept ? "Minimize" : "Fold"} <ChevronIcon dir="up" size="xs" />
            </button>
          )}
        </header>
        {only && (
          <p class="k-needs-sub m-meta" data-needs-only={only.kind}>
            Only {NEED_KINDS.find((k) => k.kind === only.kind)!.many} ·{" "}
            <button type="button" class="link" data-needs-only-clear onClick={only.clear}>
              Show all
            </button>
          </p>
        )}
        {!only && <TeamInviteNeeds invites={invites} toast={toast} />}
        {asks.length === 0 && todo.length === 0 && reviews.length === 0 ? (
          invites.length === 0 && (
            <p class="k-needs-quiet" data-needs-none>
              <Shapes />
              Nothing needs you.
            </p>
          )
        ) : hereAsks.length > 0 ? (
          <>
            <p class="k-needs-sub m-meta" data-needs-here>
              {here!.label}
            </p>
            <NeedList label={here!.label}>{hereAsks.map((i) => row(i))}</NeedList>
            {elsewhere.length > 0 && <p class="k-needs-sub m-meta">Everywhere else</p>}
            {elsewhere.length > 0 && <NeedList label="Needs you everywhere else">{elsewhere.map((i) => row(i))}</NeedList>}
          </>
        ) : (
          asks.length > 0 && <NeedList label="Needs you">{shownAsks.map((i) => row(i))}</NeedList>
        )}
        {folded > 0 && (
          <button type="button" class="k-needs-more" data-needs-more onClick={() => setMore(true)}>
            {folded} more <ChevronIcon dir="right" size="xs" />
          </button>
        )}
        {reviews.length > 0 && (
          <>
            <header class="k-needs-head" data-needs-reviews>
              <h3>Needs your review</h3>
            </header>
            <NeedList label="Needs your review">{reviews.map((i) => row(i))}</NeedList>
          </>
        )}
        {todo.length > 0 && (
          <>
            <header class="k-needs-head" data-needs-todo>
              <h3>To do</h3>
            </header>
            <NeedList label="To do">{todo.map((i) => row(i))}</NeedList>
          </>
        )}
        {theirs.map(([who, list]) => (
          <div key={who} data-needs-for={who}>
            <Row
              label=""
              title={asksFor(list.length, memberName(who))}
              open={unfolded.has(who)}
              onClick={() => setUnfolded((s) => (s.has(who) ? new Set([...s].filter((x) => x !== who)) : new Set([...s, who])))}
            >
              <NeedList label={`For ${memberName(who)}`}>{list.map((i) => row(i))}</NeedList>
            </Row>
          </div>
        ))}
      </Surface>
    </div>
  );
}
