// One native issue (M201), wherever it's drawn (M203): the platform page's
// `/p/:project/issues/:issue`, and an issue block in a daemon workspace (a
// pin onto it). Its title and description, then its timeline (M194's
// events) and its thread (M196's object room, which is its comments) in
// one column, in time order: the room's own view (../chat/room), with the
// events between its messages. Agents' posts and events say whose agents
// they are (M197), and the room says when an agent grant reaches it.
// Owners and editors edit, close, reopen, label and assign, and start an
// agent session on it (Agent on this, M265: `@arugula` in its thread, as
// them); everyone in the project comments. Where the page can send as the
// reader (the platform page), an owner or editor opens it on GitHub (M205):
// a new issue on a repo linked to its project, sent as them. Once it's
// there the header says where it lives, with a link.
//
// The view reads and changes the issue through `IssueApiContext`: the
// platform's routes as the reader by default, or what the page says it.
// It reads it again when the platform says it changed (chat's live
// stream), when the page comes back into view, and when `refresh` moves.

import { createContext, type ComponentChildren, type ComponentType } from "preact";
import { useContext, useEffect, useRef, useState } from "preact/hooks";
import type { ChatRoom, DraftSent, IssueAgent, IssueEvent, IssuePatch, IssuePatched, NativeIssue } from "../proto";
import { agentWhere, isCi } from "../agent-label";
import { chat } from "../chat-store";
import { agentFace } from "../agent-name";
import { MsgAvatar } from "../chat/avatar";
import { useLedBoards } from "../chat/project-boards";
import { RoomBody, type Between } from "../chat/room";
import { CallBar, CallButton, CallLive, useInCall } from "../chat/call-bar";
import { ThreadBeside } from "../chat/thread-beside";
import { Time } from "../ui/time";
import { Avatar } from "../kit/avatar";
import { usePlatformApi } from "../platform-api";
import { shownSession } from "../chief-of-staff";
import { Markdown } from "../ui/markdown";
import { PageHeader, type BackLink } from "../ui/page-header";
import { Chip, StateChip } from "../ui/state-chip";
import { issueTone } from "../tones";
import { usePhone, useSubscribe } from "../ui/hooks";
import { askText, openMenu, type MenuItem } from "../ui/menu";
import { IssueError, issues } from "./store";
import "./issues.css";
import { eventLine, stateLabel, whoLabel, type NameOf } from "./text";
import { CheckIcon, ChevronIcon, EditIcon, ExternalIcon } from "../ui/icons";

/** What an issue's view reads and changes it through. */
export interface IssueApi {
  get(id: string): Promise<NativeIssue>;
  events(id: string): Promise<IssueEvent[]>;
  change(id: string, p: Partial<IssuePatch>): Promise<IssuePatched>;
  /** Its thread (made the first time someone opens it). */
  thread(id: string): Promise<ChatRoom>;
  /** An issue already read. */
  known(id: string): NativeIssue | undefined;
  /** Every issue read, for the labels a project's issues have. */
  all(): NativeIssue[];
  /** Every label on the project's issues, where the reader has them
   * (UI audit #163): the menu offers those besides what `all` has. */
  labels?(project: string): Promise<string[]>;
  /** Agent on this (M265): `@arugula` in its thread as the reader. Absent
   * where the view can't write. */
  agent?(id: string): Promise<IssueAgent>;
  /** Open on GitHub (M205): send it as the reader as a new issue on
   * `repo`, one of `repos` (its project's linked repos). Absent where the
   * page can't send as the reader. */
  openOnGithub?(id: string, repo: string): Promise<DraftSent>;
  repos?(project: string): Promise<string[]>;
}

/** The platform's routes as the reader, unless the page says otherwise. */
export const IssueApiContext = createContext<IssueApi>(issues);

/** The issue's project as the reader is in it. */
export interface IssuePlace {
  /** Its id: an issue in another project isn't shown here. */
  project: string;
  /** Who's in it, for names, and whom to assign. */
  members: { account: string; name: string }[];
  /** Whether the reader opens and changes issues here. */
  writer: boolean;
  /** An account's name, when `members` doesn't have it. */
  nameOf?: NameOf;
}

/** What the view shows when there's no issue to show. */
function Gone({ what }: { what: string }) {
  return (
    <section class="issue-page" data-issue-missing>
      <p class="dim">{what}</p>
    </section>
  );
}

/** A label, as a chip: the one chip (UI audit #183), muted. */
export function LabelChip({ label, onClick }: { label: string; onClick?: (e: MouseEvent) => void }) {
  return (
    <Chip class="issue-label" data-issue-label={label} onClick={onClick}>
      {label}
    </Chip>
  );
}

export function StateTag({ i }: { i: Pick<NativeIssue, "state" | "close_reason"> }) {
  return (
    // Closed is done, not failed (UI audit #157): muted, where a forge's
    // closed PR is red. A state's chip, as a run's and a deploy's are (#183).
    <StateChip tone={issueTone(i.state)} class="issue-state" data-issue-state={i.state}>
      {stateLabel(i)}
    </StateChip>
  );
}

const menuAt = (e: MouseEvent, items: MenuItem[]) => {
  const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
  openMenu({ clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() }, items);
};

/** The label picker, under the button that opens it: the project's labels
 * (`known`) each checked when it's on, and New label…. An issue's page and
 * New issue both pick with it (UI audit #163). */
export function pickLabels(e: MouseEvent, known: Iterable<string>, on: string[], set: (label: string, on: boolean) => void) {
  const all = [...new Set([...known, ...on])].sort();
  menuAt(e, [
    { header: "Labels" },
    ...all.map((l) => {
      const has = on.includes(l);
      return { label: l, checked: has, run: () => set(l, !has) };
    }),
    ...(all.length ? ["separator" as const] : []),
    {
      label: "New label…",
      run: async () => {
        const v = (await askText("Add a label", "", "one or a few words"))?.trim();
        if (v) set(v, true);
      },
    },
  ]);
}

/** Whether a read failed because the platform couldn't be reached (or
 * didn't answer), not because it refused. */
const unreachable = (e: unknown) => !(e instanceof IssueError) || e.status >= 500;

export function IssueView({
  place,
  id,
  msg,
  thread,
  back,
  foot,
  refresh,
  Missing = Gone,
  class: cls = "",
  card,
  compact,
}: {
  place: IssuePlace;
  id: string;
  /** A comment to land on. */
  msg?: number;
  /** A comment whose replies are open beside it (`msg` is then one of them). */
  thread?: number;
  /** Over the title: the way back to a list. */
  back?: BackLink;
  /** Under the thread: where it's read from. */
  foot?: ComponentChildren;
  /** Read it again when this changes (a block's word that it changed). */
  refresh?: unknown;
  Missing?: ComponentType<{ what: string }>;
  class?: string;
  /** The issue as a board's card (Lift 5a, the platform's page): its row's properties (board, lead, worker…) as `dt`/`dd` pairs, its open ask above Activity, and lines for its answers in Activity. */
  card?: { props?: ComponentChildren; ask?: ComponentChildren; between?: Between[] };
  /** Inside an item block (Arugula #1629), whose head already says its
   * title, number and state: the view leaves those out, and its labels
   * and assignees are one line over the post, not a column beside it. */
  compact?: boolean;
}) {
  const api = useContext(IssueApiContext);
  const { toast } = usePlatformApi();
  const phone = usePhone();
  const led = useLedBoards();
  const [issue, setIssue] = useState<NativeIssue | null>(api.known(id) ?? null);
  const [events, setEvents] = useState<IssueEvent[]>([]);
  const [room, setRoom] = useState<ChatRoom | null>(null);
  const inCall = useInCall(room?.id);
  const [missing, setMissing] = useState<string | null>(null);
  const [stale, setStale] = useState<{ why: string; since: number } | null>(null);
  const [read, setRead] = useState<number | null>(null);
  const [threadError, setThreadError] = useState<string | null>(null);
  const [editing, setEditing] = useState<"title" | "body" | null>(null);
  const known = (account: string) => place.members.find((m) => m.account === account)?.name;
  const nameOf: NameOf = (account) => known(account) ?? place.nameOf?.(account);
  const writer = place.writer;

  // The issue and its timeline: now, again when the platform says it
  // changed, and when the page comes back into view (someone else may
  // have changed it meanwhile). Unreachable, what it said last stays.
  const again = () => {
    api.get(id).then(
      (i) => {
        setIssue(i);
        setMissing(null);
        setStale(null);
        setRead(Date.now());
      },
      (e: Error) => {
        if (unreachable(e)) setStale((had) => had ?? { why: e.message, since: Date.now() });
        else setMissing(e.message);
      },
    );
    api.events(id).then(setEvents, () => {});
  };
  useEffect(() => {
    again();
    api.thread(id).then(setRoom, (e: Error) => setThreadError(e.message));
    const off = chat.onObject(id, again);
    const back = () => document.visibilityState === "visible" && again();
    document.addEventListener("visibilitychange", back);
    return () => {
      off();
      document.removeEventListener("visibilitychange", back);
    };
  }, [id, api]);
  // Its thread again when control says it changed: who's on its call
  // (Arugula #2216).
  const roomId = room?.id;
  useEffect(() => (roomId ? chat.onRoom(roomId, () => void api.thread(id).then(setRoom, () => {})) : undefined), [roomId, id, api]);
  const said = useRef(refresh);
  useEffect(() => {
    if (said.current === refresh) return;
    said.current = refresh;
    again();
  }, [refresh]);
  // A comment came: the timeline may have moved too.
  useSubscribe((fn) => chat.subscribe(fn));

  if (missing && (!issue || !stale)) return <Missing what={`That issue isn't one you can read (${missing}).`} />;
  if (!issue) return stale ? <Missing what={`Arugula cloud can't be reached: ${stale.why}`} /> : <p class={`${cls} dim`}>Loading…</p>;
  if (issue.project !== place.project) return <Missing what="That issue is in another project." />;

  const change = async (patch: Partial<IssuePatch>) => {
    try {
      const r = await api.change(id, patch);
      setIssue(r.issue);
      setEvents((had) => [...had, ...r.events.filter((e) => !had.some((x) => x.id === e.id))]);
      return true;
    } catch (e) {
      toast(`Couldn't change it: ${(e as Error).message}`);
      return false;
    }
  };

  const closeMenu = (e: MouseEvent) =>
    menuAt(e, [
      { header: "Close as" },
      ...(["completed", "not_planned", "duplicate"] as const).map((reason) => ({
        label: reason === "completed" ? "Completed: it's done" : reason === "not_planned" ? "Not planned: won't be done" : "A duplicate of another issue",
        run: () => void change({ state: "closed", reason }),
      })),
    ]);

  const between: Between[] = [
    ...events.flatMap((e) => {
      const line = eventLine(e, nameOf);
      return line === null ? [] : [{ key: `e${e.id}`, at: e.at, el: <IssueEventRow e={e} line={line} nameOf={nameOf} /> }];
    }),
    ...(card?.between ?? []),
  ].sort((a, b) => a.at - b.at);

  const closedAt = issue.state === "closed" ? issue.closed_at : null;

  // Two labelled actions at most (#686): closing, and the agent. Editing
  // the title and sending it to GitHub are in ⋯.
  const more: MenuItem[] = [
    ...(writer && editing !== "title" ? [{ label: "Edit title", run: () => setEditing("title") }] : []),
    ...(writer && api.openOnGithub && api.repos && !issue.github ? [openOnGithub(issue, api.openOnGithub, api.repos, toast, again)] : []),
  ];

  return (
    <section class={`${cls} issue-page${compact ? " compact" : ""}`} data-issue={issue.id} data-issue-number={issue.number} data-stale={stale ? "" : undefined}>
      <PageHeader
        title={
          editing === "title" || compact ? null : (
            <>
              <span data-issue-title>{issue.title}</span> <span class="dim">#{issue.number}</span>
            </>
          )
        }
        named
        back={back}
        class="issue-head"
        more={more}
        actions={
          <span class="issue-actions">
            {/* Its thread's call (Arugula #1921), where control says the reader may call. */}
            {room?.call && <CallButton room={room.id} now={room.call} keyed={false} class="secondary small" />}
            {writer && api.agent && issue.state === "open" && <AgentOnThis id={id} agent={api.agent} />}
            {writer &&
              (issue.state === "closed" ? (
                <button class="secondary small" data-issue-reopen onClick={() => void change({ state: "open" })}>
                  Reopen
                </button>
              ) : (
                <span class="issue-split">
                  <button class="secondary small" data-issue-close onClick={() => void change({ state: "closed", reason: "completed" })}>
                    Close issue
                  </button>
                  <button class="secondary small" title="Close it for another reason" aria-label="Close it for another reason" data-issue-close-as onClick={closeMenu}>
                    <ChevronIcon />
                  </button>
                </span>
              ))}
          </span>
        }
        sub={
          (!compact || !!closedAt || !!issue.agent || !!issue.github) && (
            <div class="issue-meta">
              {!compact && <StateTag i={issue} />}
              {closedAt ? (
                <span>
                  closed <Time at={closedAt} long />
                </span>
              ) : null}
              {issue.agent && isCi(issue.agent) ? (
                <Chip kind="tag" title="Opened by CI from its signed events, not by a person or an agent" data-issue-ci>
                  CI
                </Chip>
              ) : (
                issue.agent && (
                  <Chip tone="teal" title={`Opened by an agent ${agentWhere(issue.agent, "a machine")}, through its owner's grant`} data-issue-agent>
                    Agent
                  </Chip>
                )
              )}
              {issue.github && (
                <a
                  class="issue-github"
                  href={`https://github.com/${issue.github.repo}/issues/${issue.github.number}`}
                  target="_blank"
                  rel="noopener noreferrer"
                  title="It was opened on GitHub: new comments here go there, and theirs come here"
                  data-issue-github
                >
                  Lives on GitHub as {issue.github.repo}#{issue.github.number} <ExternalIcon size="xs" />
                </a>
              )}
            </div>
          )
        }
      >
        {editing === "title" && (
          <TitleEdit
            title={issue.title}
            done={async (t) => {
              if (t === null || t === issue.title || (await change({ title: t }))) setEditing(null);
            }}
          />
        )}
      </PageHeader>
      {room && inCall && <CallBar room={room.id} />}
      {room && <CallLive room={room.id} now={room.call} />}
      {stale && (
        <p class="issue-stale" role="status" data-issue-stale>
          Can't reach Arugula cloud now: this is what it said {read ? <Time at={read} long /> : "last"}.
        </p>
      )}
      <div class="issue-cols">
        <aside class="issue-side" aria-label="Properties">
          <dl class="issue-props" data-issue-props>
            {!compact && (
              <div class="issue-prop">
                <dt>Status</dt>
                <dd>
                  <StateTag i={issue} />
                </dd>
              </div>
            )}
            {card?.props}
            <Labels api={api} issue={issue} change={change} writer={writer} />
            <Assignees members={place.members} issue={issue} change={change} writer={writer} nameOf={nameOf} />
          </dl>
        </aside>
        <div class="issue-main">
          <article class="issue-post" data-issue-body>
            <div class="msg-gutter">
              {issue.agent ? (
                <MsgAvatar who={`agent:${issue.agent.machine}`} name={issue.agent.machine_name || "agent"} account={issue.author || undefined} agent={issue.agent.machine} face={agentFace(issue.agent, led)} />
              ) : (
                 <MsgAvatar who={issue.author || "gone"} name={nameOf(issue.author) ?? "?"} />
              )}
            </div>
            <div class="issue-post-body">
              <div class="thread-head">
                <span class="thread-name">{whoLabel(issue.author, issue.agent, nameOf)}</span>
                <Time at={issue.created_at} long />
                {writer && editing !== "body" && (
                  <button class="secondary small issue-edit" data-issue-edit-body onClick={() => setEditing("body")}>
                    Edit
                  </button>
                )}
              </div>
              {editing === "body" ? (
                <BodyEdit
                  body={issue.body}
                  done={async (b) => {
                    if (b === null || b === issue.body || (await change({ body: b }))) setEditing(null);
                  }}
                />
              ) : issue.body.trim() ? (
                <div class="issue-text">
                  <Markdown text={issue.body} refs={null} />
                </div>
              ) : null}
            </div>
          </article>
          {card?.ask}
          {card && <h2 class="issue-activity-head">Activity</h2>}
          {room?.lead && (
            <p class="doc-meta issue-lead" data-issue-lead={room.lead.session} title="The comments here are told to it">
              Led by <b>{shownSession(room.lead.session)}</b>
              {room.lead.machine_name && ` on ${room.lead.machine_name}`}
            </p>
          )}
          <div class="issue-thread chat-thread" data-issue-thread={room?.id}>
            {room ? (
              <RoomBody room={room} phone={phone} focus={thread === undefined ? msg : undefined} embedded name={`#${issue.number}`} between={between} empty={{ title: "No comments yet" }} />
            ) : (
              <>
                {between.map((b) => (
                  <div key={b.key}>{b.el}</div>
                ))}
                <p class="thread-note" data-issue-thread-note>
                  {chat.on === false ? "Its comments are in chat, which is off for you." : threadError ? `The comments didn't load: ${threadError}` : "Loading the comments…"}
                </p>
              </>
            )}
          </div>
          {foot && <p class="issue-foot dim">{foot}</p>}
          {room && thread !== undefined && <ThreadBeside room={room} parent={thread} focus={msg} phone={phone} />}
        </div>
      </div>
    </section>
  );
}

/** Agent on this: an `@arugula` in the issue's thread, as the reader. The
 * thread then has the session's card, or the line saying why there's none
 * (or asking which box or repo). */
function AgentOnThis({ id, agent }: { id: string; agent: (id: string) => Promise<IssueAgent> }) {
  const { toast } = usePlatformApi();
  const [busy, setBusy] = useState(false);
  const go = async () => {
    setBusy(true);
    try {
      const r = await agent(id);
      toast(r.session ? "An agent session started: its card is in the comments." : "@arugula answered in the comments.");
    } catch (e) {
      toast((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <button
      class="secondary small"
      disabled={busy}
      title="Start an agent session on this issue, on the project's hosted workspace: as if you wrote @arugula in its comments"
      data-issue-agent
      onClick={() => void go()}
    >
      Agent on this
    </button>
  );
}

/** Open on GitHub (M205), in the header's ⋯: a menu of the project's linked
 * repos, each sending it there as the reader, which is the confirmation.
 * GitHub's authorization in this browser, or one of their machines. */
function openOnGithub(
  issue: NativeIssue,
  send: (id: string, repo: string) => Promise<DraftSent>,
  repos: (project: string) => Promise<string[]>,
  toast: (s: string) => void,
  sent: () => void,
): MenuItem {
  const go = async (repo: string) => {
    try {
      const v = await send(issue.id, repo);
      if (v.authorize) return location.assign(v.authorize);
      toast(v.draft.state === "sent" ? `On GitHub${v.machine ? `, sent from ${v.machine}` : ""}` : (v.draft.error ?? "Not sent: it waits in your drafts"));
      sent();
    } catch (e) {
      toast((e as Error).message);
    }
  };
  const pick = async () => {
    let list: string[];
    try {
      list = await repos(issue.project);
    } catch (err) {
      return toast((err as Error).message);
    }
    if (!list.length) return toast("Link a GitHub repo to this project first: its issue goes there");
    const r = document.querySelector("[data-page-more]")?.getBoundingClientRect();
    openMenu({ clientX: r?.left ?? 0, clientY: (r?.bottom ?? 0) + 4, preventDefault: () => {} }, [
      { header: "Open on GitHub, as you" },
      ...list.map((repo) => ({ label: `New issue on ${repo}`, run: () => void go(repo) })),
    ]);
  };
  return {
    label: "Open on GitHub",
    hint: "Send it to a linked GitHub repo as a new issue, as you. It stays here too, and new comments cross both ways.",
    run: () => void pick(),
  };
}

function IssueEventRow({ e, line, nameOf }: { e: IssueEvent; line: string; nameOf: NameOf }) {
  return (
    <div class={`issue-event ${e.kind}`} data-issue-event={e.kind} data-agent={e.agent?.machine}>
      <span class="issue-event-mark" aria-hidden="true">
        {e.kind === "closed" ? <CheckIcon size="xs" /> : e.kind === "reopened" ? "↺" : e.kind.includes("label") ? "◆" : e.kind.includes("assign") ? "●" : <EditIcon size="xs" />}
      </span>
      <span>
        <b>{whoLabel(e.actor, e.agent, nameOf)}</b> {line}{" "}
        <Time class="dim" at={e.at} long />
      </span>
    </div>
  );
}

type Change = (x: Partial<IssuePatch>) => Promise<boolean>;

function Labels({ api, issue, change, writer }: { api: IssueApi; issue: NativeIssue; change: Change; writer: boolean }) {
  // The project's labels, open issues' and closed ones' (UI audit #163),
  // where the reader has them; and those this page has seen.
  const [project, setProject] = useState<string[]>([]);
  useEffect(() => {
    if (!writer || !api.labels) return;
    let live = true;
    api.labels(issue.project).then((l) => live && setProject(l), () => {});
    return () => void (live = false);
  }, [api, issue.project, writer]);
  const pick = (e: MouseEvent) => {
    const seen = new Set(project);
    for (const i of api.all()) if (i.project === issue.project) for (const l of i.labels) seen.add(l);
    pickLabels(e, seen, issue.labels, (l, on) => void change({ labels: on ? { add: [l] } : { remove: [l] } }));
  };
  const chips = issue.labels.length ? (
    <span class="ws-tags">
      {issue.labels.map((l) => (
        <LabelChip key={l} label={l} />
      ))}
    </span>
  ) : (
    <span class="dim">None</span>
  );
  // Click to edit (Lift 5a): the labels are the button.
  return (
    <div class="issue-prop" data-issue-labels>
      <dt>Labels</dt>
      <dd>
        {writer ? (
          <button type="button" class="issue-prop-edit" title="Add or take off labels" data-issue-labels-edit onClick={pick}>
            {chips}
          </button>
        ) : (
          chips
        )}
      </dd>
    </div>
  );
}

function Assignees({
  members,
  issue,
  change,
  writer,
  nameOf,
}: {
  members: IssuePlace["members"];
  issue: NativeIssue;
  change: Change;
  writer: boolean;
  nameOf: NameOf;
}) {
  const pick = (e: MouseEvent) =>
    menuAt(e, [
      { header: "Assignees" },
      ...members.map((m) => {
        const on = issue.assignees.includes(m.account);
        return { label: m.name, checked: on, run: () => void change({ assignees: on ? { remove: [m.account] } : { add: [m.account] } }) };
      }),
    ]);
  const who = issue.assignees.length ? (
    <span class="issue-prop-who">
      {issue.assignees.map((a) => (
        <span key={a} data-issue-assignee={a}>
          <Avatar name={nameOf(a) ?? "someone who left"} /> {nameOf(a) ?? "someone who left"}
        </span>
      ))}
    </span>
  ) : (
    <span class="dim">Nobody</span>
  );
  // Click to edit (Lift 5a): the people are the button.
  return (
    <div class="issue-prop" data-issue-assignees>
      <dt>Assignees</dt>
      <dd>
        {writer ? (
          <button type="button" class="issue-prop-edit" title="Assign people in the project" data-issue-assignees-edit onClick={pick}>
            {who}
          </button>
        ) : (
          who
        )}
      </dd>
    </div>
  );
}

function TitleEdit({ title, done }: { title: string; done: (t: string | null) => void }) {
  const [t, setT] = useState(title);
  return (
    <form
      class="issue-title-edit"
      onSubmit={(e) => {
        e.preventDefault();
        if (t.trim()) done(t.trim());
      }}
    >
      <input value={t} maxLength={256} autoFocus aria-label="Title" data-issue-title-edit onInput={(e) => setT(e.currentTarget.value)} onKeyDown={(e) => e.key === "Escape" && done(null)} />
      <button class="primary" disabled={!t.trim()}>
        Save
      </button>
      <button type="button" onClick={() => done(null)}>
        Cancel
      </button>
    </form>
  );
}

function BodyEdit({ body, done }: { body: string; done: (b: string | null) => void }) {
  const [b, setB] = useState(body);
  return (
    <form
      class="issue-form issue-body-edit"
      onSubmit={(e) => {
        e.preventDefault();
        done(b);
      }}
    >
      <textarea rows={8} value={b} autoFocus aria-label="Description" data-issue-body-edit onInput={(e) => setB(e.currentTarget.value)} onKeyDown={(e) => e.key === "Escape" && done(null)} />
      <div class="prompt-buttons">
        <button class="secondary" type="button" onClick={() => done(null)}>
          Cancel
        </button>
        <button class="primary">Save</button>
      </div>
    </form>
  );
}
