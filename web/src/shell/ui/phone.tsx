// Phone layout: one pane at a time, full screen. A sheet lists sessions,
// tabs and panes to switch between, and a key bar supplies the keys a phone
// keyboard lacks.

import { EmptyLine, EmptyState } from "../../shared/ui/block-states";
import { openSettings } from "./settings-route";
import { DOCS_TO } from "./docs-route";
import { openPlatform, platformHref } from "../platform-links";
import { useState } from "preact/hooks";
import { paneIds, tabLabel, type Client } from "../client";
import { EXPIRE_TITLE, gateKey } from "../../shared/proto";
import { useSubscribe } from "../../shared/ui/hooks";
import { useBackdropClose } from "../../shared/ui/modal";
import { AttentionBadge } from "./attention";
import { HostCrumb, HostSection } from "./hosts";
import { hasBoards, hasChat, openBoards, openChat, openRoom } from "./place-links";
import { noticeRoom, noticeTitle, sortNotices } from "../../shared/notice";
import { GrantActs } from "./grant-acts";
import { ChatTabBadge, openChanges, openIssue, openPort, openPr } from "../blocks";
import { startAgent } from "./agent-dialog";
import { pickConversation } from "./conversations";
import { pickApp, openSandboxes } from "../labs-load";
import { openPicker } from "./picker";
import { confirmClosePane, confirmCloseTab } from "./close-tab";
import { NotifySection } from "./notify";
import { openDeveloper } from "./developer";
import { openMachineTelemetry } from "./machine-telemetry";
import { openSharing } from "./sharing";
import { openGettingStarted } from "./welcome";
import { openGoTo } from "../../shared/kit/frame/goto";
import { GateWhy } from "./gate-why";
import { PointChoices, pointOf } from "./point-choices";
import { shareSession } from "./people";
import { accountHeader, useAccount } from "./app-bar";
import { docShareItems } from "./doc-share";
import { needsYou, placeOf, sortNeedsYou } from "../../shared/needs-you";
import { Chip } from "../../shared/ui/state-chip";
import { PaneCardChip } from "./pane-card";
import type { ComponentChildren } from "preact";
import { ArrowIcon, AttachIcon, BackIcon, ChevronIcon, IconButton, PinIcon, PipeKeyIcon, SlashKeyIcon, TildeKeyIcon } from "../../shared/ui/icons";
import { sessionGroups } from "../../shared/session-pins";
import { sessionPins } from "../../shared/session-pins-store";
import { pinnedHere } from "../pins";

/** `back`: in the app's frame, a ‹ that leaves the pane (Arugula #1813): Back, or the app's Home with no page behind it. */
export function PhoneHeader({ client, back = false }: { client: Client; back?: boolean }) {
  const [open, setOpen] = useState(false);
  const tab = client.tabView();
  const session = client.state?.sessions.find((s) => s.id === client.session);
  const panes = tab ? paneIds(tab) : [];
  const active = client.active();
  return (
    <>
      <header class="bar phone-bar">
        {back && (
          <IconButton label="Back" class="bar-btn sq" data-phone-back onClick={() => (history.length > 1 ? history.back() : location.assign("/"))}>
            <BackIcon />
          </IconButton>
        )}
        <button class="sheet-button" aria-expanded={open} onClick={() => setOpen(!open)}>
          {client.shownPanes().some((p) => {
            const i = client.info(p);
            return !!i && needsYou(i);
          }) || client.state?.notices?.length ? <span class="att needs_input">●</span> : "☰"} <HostCrumb />
          {session && (
            <>
              <span class="crumb">{session.name}</span> <ChevronIcon dir="right" />{" "}
              {tab && client.tabMachine(tab.id) && <Chip kind="tag" class="chip-gap">VM</Chip>}
              <span class="crumb">{tab ? tabLabel(client, tab) : ""}</span>
            </>
          )}
        </button>
        {panes.length > 1 && (
          <span class="pane-pos">
            <span class="pane-dots" aria-hidden="true">
              {panes.map((p) => (
                <i key={p} class={p === active ? "on" : undefined} />
              ))}
            </span>
            <span class="pane-count">
              {panes.indexOf(active ?? -1) + 1}/{panes.length}
            </span>
          </span>
        )}
      </header>
      {/* The pane's card, under its title: a tap opens its sheet. */}
      {active !== undefined && client.info(active)?.session_project && (
        <div class="phone-work">
          <PaneCardChip client={client} pane={active} room={Math.floor((window.innerWidth - 24) / 6.5)} />
        </div>
      )}
      {open && <PhoneSheet client={client} close={() => setOpen(false)} />}
    </>
  );
}

const TABS = [
  ["here", "Here"],
  ["machines", "Machines"],
  ["more", "More"],
] as const;

function PhoneSheet({ client, close }: { client: Client; close: () => void }) {
  const state = client.state!;
  // The sheet is mounted fresh each time it opens, so it always lands on Here.
  const [tab, setTab] = useState<(typeof TABS)[number][0]>("here");
  // A drag that starts in the sheet and ends above it keeps it open (Arugula #2184).
  const backdrop = useBackdropClose(close, (t) => !t.closest(".sheet"));
  const active = client.active();
  // Other sessions fold to a line each, so the one in use (and what's
  // below it) isn't pushed off the screen; a tap opens one.
  const [unfolded, setUnfolded] = useState<Set<number>>(() => new Set(client.session === null ? [] : [client.session]));
  const fold = (id: number) => {
    const next = new Set(unfolded);
    if (!next.delete(id)) next.add(id);
    setUnfolded(next);
  };
  // What needs you, as the bell counts it: not what only finished (UI
  // audit #154). In the order the swarm's rail and the drawer share
  // (#451): gates first (M34: a release waiting for a person is the most
  // likely reason to have opened this on a phone), the other asks, then
  // the failures, each oldest first.
  // The shown project's sessions only, as the sidebar (Arugula #1347).
  const shown = client.shownSessions();
  const inView = new Set(client.shownPanes());
  const wanting = sortNeedsYou(
    state.panes.filter((p) => inView.has(p.id) && needsYou(p)),
    (p) => placeOf(p, p.id),
  );
  // The sessions as the sidebar puts them: those that need you, then the
  // ones you pinned (Arugula iss_c0fd27ac196647fa7c857dc3659a0098), then
  // the rest as they were.
  useSubscribe((fn) => sessionPins.subscribe(fn));
  const pinned = pinnedHere(client);
  const asks = (id: number) =>
    shown
      .find((s) => s.id === id)!
      .tabs.flatMap((t) => {
        const v = client.tabView(t);
        return v ? paneIds(v) : [];
      })
      .some((p) => {
        const i = client.info(p);
        return !!i && needsYou(i);
      });
  const sessions = sessionGroups(shown, pinned, (s) => ({ id: s.id, group: asks(s.id) ? "needs" : "idle" })).flatMap((g) => g.rows);
  // Cards that belong to no pane (#551): a mention no session took.
  const notices = sortNotices((state.notices ?? []).map((n) => ({ n })));
  const act = (fn: () => void) => () => {
    fn();
    close();
  };
  const session = client.session;
  // #331: with no session, what opens a tab opens a session for it.
  const where = session ?? undefined;
  const owner = !state.roles;
  // Someone who only watches this session (a viewer, or a read-only link's
  // page) gets nothing that types or changes it (UI audit #149).
  const watching = client.role() === "viewer";
  const closeTab =
    client.tab !== null && (client.tabMachine(client.tab) || paneIds(client.tabView(client.tab)!).length > 1);
  return (
    <div class="sheet-backdrop" {...backdrop}>
      <nav class="sheet" onClick={(e) => e.stopPropagation()}>
        <div class="sheet-panel" role="tabpanel" id={`sheet-panel-${tab}`} aria-labelledby={`sheet-tab-${tab}`} data-sheet-panel={tab}>
          {tab === "here" && (
            <>
            {(wanting.length > 0 || notices.length > 0) && (
              <section class="sheet-card needs-you">
                <h2>Needs you</h2>
                {notices.map(({ n }) => (
                  <div key={n.key} class="sheet-row" data-notice={n.key}>
                    <button
                      class="sheet-item"
                      onClick={act(() => {
                        // A grant card is answered by its buttons (#578).
                        if (n.kind === "grant_ask") return;
                        client.dismissNotice(n.key);
                        const room = noticeRoom(n);
                        if (room) openRoom(room);
                      })}
                    >
                      <span class="att needs_input">●</span> <span class="sheet-wants">{noticeTitle(n)}</span>
                    </button>
                    {n.kind === "grant_ask" ? (
                      <GrantActs n={n} sheet done={() => client.dismissNotice(n.key)} />
                    ) : (
                      <button class="sheet-act primary" data-notice-dismiss={n.key} onClick={() => client.dismissNotice(n.key)}>
                        Dismiss
                      </button>
                    )}
                  </div>
                ))}
                {wanting.map((p) => {
                  const may = client.role(client.sessionOfTab(client.tabOfPane(p.id)?.id ?? -1) ?? null) !== "viewer";
                  const rerun = p.reason?.actions.includes("rerun") && may;
                  const gate = p.reason?.kind === "gate" ? p.reason.gate : undefined;
                  // #621: a decision point's question is answered, not approved.
                  const point = pointOf(gate);
                  return (
                    <div key={p.id} class="sheet-row" data-wants={p.id}>
                      <button class="sheet-item" onClick={act(() => client.setActive(p.id))}>
                        <AttentionBadge state={p.attention} reason={p.reason} />{" "}
                        <span class="sheet-wants">
                          {p.reason?.headline || client.title(p.id) || p.current?.text || p.last?.text || p.cwd || `pane %${p.id}`}
                          {gate && <GateWhy gate={gate} compact />}
                        </span>
                      </button>
                      {rerun && (
                        <button class="sheet-act primary" data-rerun={p.id} onClick={act(() => void client.act({ action: "rerun", pane: p.id }))}>
                          Rerun
                        </button>
                      )}
                      {gate && point && may && (
                        <PointChoices
                          point={point}
                          cls="sheet-act primary"
                          answer={(answer) => act(() => void client.act({ action: "answer", pane: p.id, id: gateKey(gate), content: { answer } }))()}
                        />
                      )}
                      {gate && !point && may && (
                        <button class="sheet-act primary" data-approve-gate={p.id} onClick={act(() => void client.act({ action: "allow", pane: p.id, id: gateKey(gate) }))}>
                          Approve
                        </button>
                      )}
                      {gate && may && p.reason?.actions.includes("expire") && (
                        <button
                          class="sheet-act primary"
                          data-expire-gate={p.id}
                          title={EXPIRE_TITLE}
                          onClick={act(() => void client.act({ action: "expire", pane: p.id, id: gateKey(gate) }))}
                        >
                          Expire
                        </button>
                      )}
                    </div>
                  );
                })}
              </section>
            )}
            {wanting.length === 0 && notices.length === 0 && (
              <section class="sheet-group sheet-needs-none" data-needs-none>
                <h2>Needs you</h2>
                <EmptyLine>Nothing right now.</EmptyLine>
              </section>
            )}
              {/* What a phone is opened for most: right at the top. */}
              {!watching && (
              <div class="sheet-actions sheet-quick">
                <button
                  data-new-tab
                  onClick={act(() =>
                    client.intent(session !== null ? { op: "new_tab", session, from_pane: active ?? null } : { op: "new_session", name: null, from_pane: null }),
                  )}
                >
                  New tab
                </button>
                <button data-new-agent onClick={act(() => startAgent(client, { session: where, from: active }))}>
                  New agent
                </button>
                {hasChat() ? (
                  <button data-open-chat onClick={act(() => openChat())}>
                    Chat
                  </button>
                ) : (
                  <button data-new-chat onClick={act(() => void client.newChat({ session: where ?? undefined }))}>
                    New chat
                  </button>
                )}
                {owner && (
                  <button
                    data-conversations
                    onClick={act(() => pickConversation(client, { session: where, cwd: (active !== undefined && client.cwd(active)) || undefined }, true))}
                  >
                    Your work
                  </button>
                )}
              </div>
              )}
            <section class="sheet-sessions">
              <h2>Sessions</h2>
              {sessions.map((s) => {
                const open = unfolded.has(s.id);
                const here = s.id === session;
                const pin = pinned.includes(s.id);
                return (
                  <div key={s.id} class={here ? "sheet-card sheet-session here" : "sheet-card sheet-session"}>
                    <button class="sheet-session-head" aria-expanded={open} data-session={s.id} data-session-pinned={pin || undefined} onClick={() => fold(s.id)}>
                      <span class="fold"><ChevronIcon open={open} /></span>
                      <span class="name">{s.name}</span>
                      {pin && (
                        <span class="sheet-pinned" role="img" title="Pinned" aria-label="Pinned">
                          <PinIcon size="xs" />
                        </span>
                      )}
                      <span class="sheet-count">
                        {s.tabs.length} tab{s.tabs.length === 1 ? "" : "s"}
                      </span>
                    </button>
                    {open &&
                      s.tabs.map((tid) => {
                        const t = client.tabView(tid);
                        if (!t) return null;
                        const panes = paneIds(t);
                        return (
                          <div key={tid} class="sheet-tab">
                            <button class={tid === client.tab ? "sheet-item current" : "sheet-item"} onClick={act(() => client.selectTab(tid))}>
                              {(client.tabMachine(tid) || panes.some((p) => client.machine(p))) && <Chip kind="tag" class="chip-gap">VM</Chip>}
                              <span class="label">{tabLabel(client, t)}</span>
                              {panes.length > 1 && <span class="sheet-count">{panes.length}</span>}
                              <ChatTabBadge client={client} panes={panes} />
                            </button>
                            {panes.length > 1 &&
                              panes.map((p, i) => (
                                <button
                                  key={p}
                                  class={p === active ? "sheet-item sheet-pane current" : "sheet-item sheet-pane"}
                                  onClick={act(() => client.setActive(p))}
                                >
                                  {/* Shells often title every pane alike; the number tells them apart. */}
                                  <span class="pane-number">{i + 1}</span>
                                  <span class="label">{client.title(p) || client.cwd(p) || `pane %${p}`}</span>
                                </button>
                              ))}
                          </div>
                        );
                      })}
                  </div>
                );
              })}
              {shown.length === 0 && (
                <EmptyState
                  where="page"
                  data-sheet-no-sessions
                  title="No sessions yet."
                  why="A session holds tabs, and each tab its panes."
                  action={
                    !state.roles && (
                      <button class="primary" onClick={act(() => client.intent({ op: "new_session", name: null, from_pane: active ?? null }))}>
                        New session
                      </button>
                    )
                  }
                />
              )}
            </section>
            </>
          )}
          {tab === "machines" && <HostSection close={close} />}
          {tab === "more" && (
            <>
              {!watching && (active !== undefined || closeTab || (owner && session !== null)) && (
                <section class="sheet-group">
                  <h2>This pane</h2>
                  <div class="sheet-actions">
                    {active !== undefined && <button onClick={act(() => openPicker(client, active, true))}>Go to directory</button>}
                    {active !== undefined && (
                      <button onClick={act(() => client.intent({ op: "split", pane: active, edge: "right" }))}>Split pane</button>
                    )}
                    {active !== undefined && client.tab !== null && client.tabMachine(client.tab) && (
                      <button onClick={act(() => client.intent({ op: "split", pane: active, edge: "right", local: true }))}>Split (local)</button>
                    )}
                    {/* #237: the session menu's Share session…, the same picker. */}
                    {owner && session !== null && (
                      <button data-share-session onClick={act(() => shareSession(session))}>
                        Share session…
                      </button>
                    )}
                    {active !== undefined &&
                      owner &&
                      client.info(active)?.type === "doc" &&
                      docShareItems(client, active).map((i) =>
                        typeof i === "string" || !("run" in i) ? null : (
                          <button key={i.label} data-doc-share={i.label} disabled={i.disabled} title={i.hint} onClick={act(i.run)}>
                            {i.label}
                          </button>
                        ),
                      )}
                    {active !== undefined && (
                      <button class="danger" onClick={act(() => confirmClosePane(client, active))}>
                        Close pane
                      </button>
                    )}
                    {closeTab && (
                      <button class="danger" onClick={act(() => client.tab !== null && confirmCloseTab(client, client.tab))}>
                        {client.tabMachine(client.tab!) ? "Close tab and machine" : "Close tab"}
                      </button>
                    )}
                  </div>
                </section>
              )}
              <section class="sheet-group">
                <h2>Open</h2>
                <div class="sheet-actions">
                  <button data-open-palette onClick={act(() => openGoTo())}>
                    Go to…
                  </button>
                  {owner && client.has("studio") && (
                    <button data-studio-apps onClick={act(() => pickApp(client, { session: where }, true))}>
                      Studio apps
                    </button>
                  )}
                  {owner && (
                    <button data-open-pr onClick={act(() => void openPr(client, { session: where }))}>
                      Pull request
                    </button>
                  )}
                  {owner && (
                    <button data-open-issue onClick={act(() => void openIssue(client, { session: where }))}>
                      Issue
                    </button>
                  )}
                  {hasBoards(client) && (
                    <button data-open-boards onClick={act(() => openBoards())}>
                      Boards
                    </button>
                  )}
                  {owner && platformHref(DOCS_TO) && (
                    <button data-open-docs onClick={act(() => openPlatform(DOCS_TO))}>
                      Docs
                    </button>
                  )}
                  {active !== undefined && owner && (
                    <button data-changes onClick={act(() => openChanges(client, active))}>
                      Changes
                    </button>
                  )}
                  {!watching && active !== undefined && (
                    // Where the active pane runs: its machine, or this host.
                    <button onClick={act(() => void openPort(client, { split: active, host: client.machine(active)?.id, local: !client.machine(active) }))}>
                      Open port
                    </button>
                  )}
                  {!watching && client.has("vms") && session !== null && (
                    <button onClick={act(() => void client.newVm({ session, tab: true }))}>New VM tab</button>
                  )}
                  {client.has("vms") && <button onClick={act(() => openSandboxes(client))}>Sandboxes</button>}
                  {!watching && (
                    <button onClick={act(() => client.intent({ op: "new_session", name: null, from_pane: active ?? null }))}>New session</button>
                  )}
                </div>
              </section>
              <section class="sheet-group sheet-you">
                <h2>You</h2>
                <NotifySection client={client} session={session} />
                <AccountSection close={close} />
                <div class="sheet-actions">
                  <button data-open-settings onClick={act(() => openSettings())}>
                    Settings
                  </button>
                  <button data-getting-started-open onClick={act(() => openGettingStarted(undefined, client))}>
                    Getting started
                  </button>
                  {owner && <button onClick={act(() => openMachineTelemetry(client))}>Usage and crash reports</button>}
                  {owner && <button onClick={act(() => openSharing(client))}>Guest SSH access</button>}
                  {owner && <button onClick={act(() => openDeveloper(client))}>Developer settings</button>}
                </div>
              </section>
            </>
          )}
        </div>
        <div class="seg touch sheet-tabs" role="tablist" aria-label="Sheet">
          {TABS.map(([id, label]) => (
            <button
              key={id}
              role="tab"
              id={`sheet-tab-${id}`}
              aria-selected={tab === id}
              aria-controls={`sheet-panel-${id}`}
              tabIndex={tab === id ? 0 : -1}
              data-sheet-tab={id}
              onClick={() => setTab(id)}
              onKeyDown={(e) => {
                const to = TABS[TABS.findIndex(([t]) => t === tab) + (e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0)];
                if (!to || to[0] === tab) return;
                setTab(to[0]);
                document.getElementById(`sheet-tab-${to[0]}`)?.focus();
              }}
            >
              {label}
              {id === "here" && wanting.length > 0 && <span class="sheet-tab-dot" role="img" aria-label="needs you" />}
            </button>
          ))}
        </div>
      </nav>
    </div>
  );
}

/** #820: the account menu's items (the bar's, on a desktop), so a phone
 * can remove a machine or a device, manage a team and reach sign-in. None
 * on a daemon's own page. */
function AccountSection({ close }: { close: () => void }) {
  const account = useAccount();
  if (!account) return null;
  const run = (fn: () => void) => () => {
    close();
    fn();
  };
  return (
    <section class="sheet-account" data-sheet-account>
      <h2>{accountHeader(account.login())}</h2>
      <div class="sheet-actions">
        {account.items().flatMap((item) =>
          typeof item === "object" && "run" in item
            ? [
                <button key={item.label} aria-label={item.label} disabled={item.disabled} onClick={run(item.run)}>
                  {item.label}
                </button>,
              ]
            : [],
        )}
        <button data-sheet-sign-out aria-label="Sign out" onClick={run(() => account.signOut())}>
          Sign out
        </button>
      </div>
    </section>
  );
}

const KEYS: { label: string; text?: string; icon?: ComponentChildren; bytes?: string; app?: string; mod?: "ctrl" | "alt" }[] = [
  { label: "Esc", text: "Esc", bytes: "\x1b" },
  { label: "Tab", text: "Tab", bytes: "\t" },
  { label: "Ctrl", text: "Ctrl", mod: "ctrl" },
  { label: "Alt", text: "Alt", mod: "alt" },
  { label: "Left", icon: <ArrowIcon dir="left" size="lg" />, bytes: "\x1b[D", app: "\x1bOD" },
  { label: "Up", icon: <ArrowIcon dir="up" size="lg" />, bytes: "\x1b[A", app: "\x1bOA" },
  { label: "Down", icon: <ArrowIcon dir="down" size="lg" />, bytes: "\x1b[B", app: "\x1bOB" },
  { label: "Right", icon: <ArrowIcon dir="right" size="lg" />, bytes: "\x1b[C", app: "\x1bOC" },
  { label: "Pipe", icon: <PipeKeyIcon />, bytes: "|" },
  { label: "Tilde", icon: <TildeKeyIcon />, bytes: "~" },
  { label: "Slash", icon: <SlashKeyIcon />, bytes: "/" },
];

export function KeyBar({ client }: { client: Client }) {
  useSubscribe((fn) => client.subscribe(fn));
  const enc = new TextEncoder();
  return (
    <div class="keybar" role="toolbar" aria-label="Extra keys">
      <div class="keybar-keys">
      {KEYS.map((k) => {
        const on = k.mod ? client.modifiers[k.mod] : false;
        return (
          <button
            key={k.label}
            // A word key is named by its word (a label that differs fails axe's
            // label-content-name-mismatch); a drawn one by its label.
            aria-label={k.icon ? k.label : undefined}
            class={on ? "key on" : "key"}
            aria-pressed={k.mod ? on : undefined}
            // Keep focus (and the on-screen keyboard) on the terminal.
            onPointerDown={(e) => e.preventDefault()}
            onClick={() => {
              const pane = client.active();
              if (pane === undefined) return;
              if (k.mod) {
                client.modifiers = { ...client.modifiers, [k.mod]: !client.modifiers[k.mod] };
                client.emit();
                return;
              }
              const view = client.panes.get(pane)?.view;
              const seq = view?.appCursor && k.app ? k.app : k.bytes!;
              client.input(pane, enc.encode(seq));
            }}
          >
            {k.icon ?? k.text}
          </button>
        );
      })}
      </div>
      {/* M70: a photo, or the camera, into the pane. Pinned at the end,
          at the end of the row. */}
      <button
        class="key attach"
        title="Attach file"
        aria-label="Attach file"
        onPointerDown={(e) => e.preventDefault()}
        onClick={() => {
          const pane = client.active();
          if (pane !== undefined) void client.attachFiles(pane);
        }}
      >
        <AttachIcon />
      </button>
    </div>
  );
}
