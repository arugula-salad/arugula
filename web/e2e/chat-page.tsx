// The fixture page for Chat in the app's frame (Lift 6c, Arugula #1485,
// and #1522's Agents section): the platform page itself (its router, rail,
// top bar and Chat) over a fake control, so no daemon or control is
// involved. A team project, Arugula, with three channels, two DMs, the
// reader's chief of staff, #agents and a channel per board (two of them
// closed). chat-page.spec.ts builds this with Vite and serves it at
// /p/prj_aaaa0002/…; `window.__fx` is the spec's hand.

import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/frame.css";
import "../src/platform/platform.css";
import "../src/shared/fields.css";
import "../src/shared/buttons.css";
import { PlatformApiContext, type PlatformApi } from "../src/shared/platform-api";
import { MenuLayer, PromptLayer } from "../src/shared/ui/menu";
import { apply as applyAppearance } from "../src/shared/appearance";
import { AppearanceLayer } from "../src/shared/ui/appearance";
import { platformApi } from "../src/platform/api";
import { PlatformPage } from "../src/platform/page";
import { chat } from "../src/shared/chat-store";
import { localBackend, setSeenBackend } from "../src/shared/seen";
import type { ChatLive, ChatMentionStatus, ChatMessage, ChatOpen, ChatReached, ChatRoom, ChatThreadAgent, LayoutChange, PlaceLayout, ProjectBoard } from "../src/shared/proto.gen";
import { applyHere, blank } from "../src/shared/place-layout";
import type { ChatTag } from "../src/shared/chat/tags";
import type { ChiefLive } from "../src/shared/chief-of-staff";

const P = "prj_aaaa0002";
const TEAM = "tm_1";
const T0 = Date.UTC(2026, 10, 27, 9, 0);

const room = (id: string, name: string, more: Partial<ChatRoom> = {}): ChatRoom => ({
  id,
  kind: "channel",
  team: TEAM,
  name,
  machine: null,
  machine_name: null,
  target: null,
  project: null,
  with: null,
  others: [],
  private: false,
  last: 3,
  read: 3,
  unread: 0,
  mentions: 0,
  wants: 0,
  muted: false,
  level: "all",
  level_own: false,
  archived: false,
  writable: true,
  topic: "",
  description: "",
  pins: 0,
  topic_writable: true,
  staff: false,
  ...more,
});

const person = (account: string, name: string) => ({ account, name, dnd: false });
const board = (id: string, title: string, lead: boolean, closed = false): ProjectBoard =>
  ({
    id,
    project: P,
    title,
    created_by: "acct_a",
    created_at: T0,
    updated_at: T0,
    goal: "",
    done_note: closed ? "done" : "",
    closed_by: closed ? "acct_a" : "",
    ...(closed ? { closed_at: T0 } : {}),
    progress: { done: 0, total: 0 },
    ...(lead ? { lead: { machine: "m_dust", machine_name: "dust", session: title, at: T0 } } : {}),
  }) as unknown as ProjectBoard;

const boardList: ProjectBoard[] = [
  board("brd_00000000000000000000000000000001", "Design lift", true),
  board("brd_00000000000000000000000000000002", "A2P", true),
  board("brd_00000000000000000000000000000003", "Product improvements", false),
  board("brd_00000000000000000000000000000004", "Rail and Machines", false),
  board("brd_00000000000000000000000000000005", "Old launch", false, true),
  board("brd_00000000000000000000000000000006", "Spring cleaning", false, true),
];

/** The sessions leading the staff room and #1412's thread (Arugula #1439). */
const COS = { machine: "m_dust", machine_name: "dust", session: `Chief of staff · ${P}` };
const ISSUE_LEAD = { machine: "m_dust", machine_name: "dust", session: "1412" };

const rooms: ChatRoom[] = [
  // A team channel tags its team's projects' boards (Arugula #1582).
  // Calls are on here (Arugula #1921, call.spec.ts), and nobody's on one yet.
  room("ch_00000001", "general", { topic: "everyone on the team", tag_projects: [P], call: { people: [] } }),
  room("ch_00000002", "design", { tag_projects: [P] }),
  room("ch_00000003", "launch", { unread: 2, mentions: 1, last: 5 }),
  // Unread on "mentions" with none of you: bold, no count; and a muted room's unread: dim (#1623).
  room("ch_00000004", "random", { unread: 3, level: "mentions" }),
  room("ch_00000005", "noise", { unread: 4, level: "nothing", muted: true }),
  // Jake's on a call here, and the reader isn't (Arugula #2216).
  room("dm_00000001", "Jake", { kind: "dm", with: person("acct_b", "Jake"), others: [person("acct_b", "Jake")], call: { people: ["acct_b"], names: ["Jake"] } }),
  // A call on now, with Mira on it (Arugula #2219).
  room("dm_00000002", "Mira", { kind: "dm", with: person("acct_c", "Mira"), others: [person("acct_c", "Mira")], last: 6, read: 6, call: { people: ["acct_c"], names: ["Mira"] } }),
  // The reader's chief of staff (#1275): a DM of them and their agents.
  room("dm_00000003", "Chief of staff", { kind: "dm", staff: true, project: P, others: [], lead: COS }),
  // #agents: the project's own thread (#1522).
  room("ob_00000001", "agents", { kind: "object", team: null, target: P, project: P, topic: "work across boards: deploys, merge order, holds", unread: 1, last: 6 }),
  // Two boards' channels exist; the rest are made when first opened.
  room("ob_00000002", "Design lift", { kind: "object", team: null, target: boardList[0]!.id, project: P }),
  room("ob_00000003", "Product improvements", { kind: "object", team: null, target: boardList[2]!.id, project: P, unread: 2, wants: 2, last: 4 }),
  // An issue's comments: never listed in Chat.
  room("ob_00000009", "#1412", { kind: "object", team: null, target: "iss_00000000000000000000000000001412", project: P, unread: 1, lead: ISSUE_LEAD }),
];

const msg = (seq: number, name: string, text: string, more: Partial<ChatMessage> = {}): ChatMessage => ({
  seq,
  at: T0 + seq * 7 * 60_000,
  author: name === "Sam" ? "acct_a" : `acct_${name.toLowerCase().replace(/\W/g, "")}`,
  name,
  text,
  quote: null,
  pane: null,
  mentions: [],
  edited: null,
  deleted: null,
  imported: null,
  agent: null,
  reactions: [],
  files: [],
  pinned: false,
  also: false,
  ...more,
});
const agent = (session: string) => ({ machine: "m_dust", machine_name: "dust", session });
const B1 = boardList[0]!.id;
const B2 = boardList[1]!.id;
/** The leads of the open boards. */
const LEADS = boardList.filter((b) => !b.closed_at && b.lead).map((b) => b.id);
/** A message's tags and who it reached (#1522's wire, shared/chat/tags):
 * a status a lead (#1560's icon), in `states` by board, else read. */
const said = (tags: ChatTag[], reached: ChatReached, states: Record<string, ChatMentionStatus["state"]> = {}) =>
  ({
    tags,
    reached,
    mention_status: [
      ...reached.leads.map((b) => {
        const session = boardList.find((x) => x.id === b)!.title;
        return { machine: "m_dust", machine_name: "dust", for_session: session.toLowerCase().replace(/\W+/g, "-"), session, state: states[b] ?? "read" };
      }),
      ...(reached.cos ? [{ machine: "m_dust", machine_name: "dust", for_session: "chief-of-staff", session: "Chief of staff", state: "answered" as const, reply: 6 }] : []),
    ],
  }) as Partial<ChatMessage>;

/** #1522's delivery rules, for a post of the reader's (a person's): in
 * #agents every lead, and the chief of staff when tagged; in a board's
 * channel its lead, and its workers for @here or @channel. */
function reachedBy(r: ChatRoom, tags: ChatTag[]): ChatReached {
  const cos = tags.some((t) => t.kind === "cos");
  if (r.target === P) return { leads: LEADS, all: true, ...(cos ? { cos } : {}) };
  const own = boardList.find((b) => b.id === r.target);
  const others = tags.flatMap((t) => (t.kind === "board" ? [t.board] : []));
  const workers = tags.some((t) => t.kind === "channel") ? 3 : tags.some((t) => t.kind === "here") ? 2 : 0;
  return { leads: [...(own?.lead ? [own.id] : []), ...others], ...(workers ? { workers } : {}), ...(cos ? { cos } : {}) };
}

const messages: Record<string, ChatMessage[]> = {
  ch_00000001: [msg(1, "Jake", "Morning. The pin goes out at noon.", { thread: { replies: 1, last: T0 + 20 * 60_000, repliers: [], following: false, read: 0, unread: 0, mentions: 0 } }), msg(2, "Sam", "Thanks. I'll watch the cloud specs."), msg(3, "Mira", "Docs are ready for review.")],
  // An agent's post in a team channel: control read its `@Design lift` from its text (Arugula #1582).
  ch_00000002: [
    msg(1, "ux pass", "@Design lift the rail spacing is ready for a look.", { agent: agent("ux pass"), ...said([{ kind: "board", board: B1, text: "Design lift" }], { leads: [B1] }) }),
    msg(2, "Design lift", "Looking now.", { agent: agent("Design lift") }),
    // Older tags by machine (Arugula #1653): drawn as the role they name.
    msg(3, "Jake", "@dust/cos and @dust/chief-of-staff-prj-aaaa0002, is the pin out? @dust/design-lift too.", { mentions: ["machine:m_dust"] }),
  ],
  ob_00000001: [
    msg(1, "Chief of staff", "**Holding merges** 10:00–12:00 for CI lab maintenance. Keep queueing PRs; I'll lift the hold at 12.", { agent: agent("Chief of staff"), ...said([], { leads: LEADS, all: true }) }),
    msg(2, "Launch: engineering", "@Design lift @A2P the cloud pin waits on `cloud#305`. Merge order once the hold lifts: #2920, then #2929.", {
      agent: agent("Launch: engineering"),
      // Its repliers: Sam's issue agent, Sam, and the chief of staff, each
      // agent under its mark, not Sam's picture (Arugula #2019).
      thread: {
        replies: 3,
        last: T0 + 46 * 60_000,
        repliers: [
          { account: "acct_a", name: "Sam", dnd: false, agent: ISSUE_LEAD },
          { account: "acct_a", name: "Sam", dnd: false },
          { account: "acct_a", name: "Sam", dnd: false, agent: COS },
        ],
        following: true,
        read: 0,
        unread: 0,
        mentions: 0,
      },
      ...said([{ kind: "board", board: B1, text: "Design lift" }, { kind: "board", board: B2, text: "A2P" }], { leads: [B1, B2] }, { [B2]: "waiting" }),
    }),
    msg(3, "Onboarding", "@here is anyone touching `onboarding.spec.ts` today? #1412 changes its copy.", { agent: agent("Onboarding"), ...said([{ kind: "here", text: "here" }], { leads: [B1], active: true }, { [B1]: "working" }) }),
    msg(4, "Rail and Machines", "#2418 merged: the rail caret sits under the project mark.", { agent: agent("Rail and Machines"), ...said([], { leads: [] }) }),
    msg(5, "Sam", "@cos let docs-only PRs through the hold.", said([{ kind: "cos", text: "cos" }], { leads: LEADS, all: true, cos: true })),
    msg(6, "Chief of staff", "Done. Docs-only PRs merge now; the rest wait for 12:30.", { agent: agent("Chief of staff"), ...said([], { leads: LEADS, all: true }) }),
  ],
  // The staff room and an issue's thread tell their lead of every post, and
  // the issue's starter of its lead's own (#1678): control keeps a status of
  // each. The lead's shows once it has read or answered the post, or didn't
  // get it, not on its way (Arugula #1751, #1877); a mention shows always.
  dm_00000003: [
    msg(1, "Sam", "What's left before the cut?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: COS.session, state: "working" }] }),
    msg(2, "Sam", "@dust/lab rerun the lab too.", { mentions: ["machine:m_dust"], mention_status: [{ machine: "m_dust", machine_name: "dust", for_session: "lab", session: "lab", state: "delivered" }] }),
    msg(3, "Sam", "Thanks.", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: COS.session, state: "read" }] }),
    // Its answer, under its ✦ (Arugula #1880).
    msg(4, "Sam", "Two cards left: #2920 goes first, then #2929.", { agent: COS }),
    // Arugula's own line, as control writes it (#1870): no author, `via`
    // `arugula`, and the cleared ask's link, which unfurls (Arugula #2049).
    msg(5, "", `#2045 closed when its PR merged before you answered [“OK as written?”](${location.origin}/p/${P}/boards/${boardList[0]!.id}/asks/ask_cleared), so the recommended pick was kept: “Yes”. Reply here to change it.`, { author: "", via: "arugula" }),
    // Its log line (Arugula #2091): the daemon's post with `line`, kept by
    // control under `via` `system` and still its agent's.
    msg(6, "Sam", "Done alone (1 of 50 today): closed %12 \"lint\", an agent your card started", { agent: COS, via: "system" }),
    // Its real message after it: a message of its own, with its head.
    msg(7, "Sam", "The cut is green.", { agent: COS }),
    // The platform's line, its Markdown link a link (Arugula #2091).
    msg(8, "", "F-0042 · agent bug · the pin didn't move → [#108](/issues/iss_108)", { author: "", via: "system" }),
    // Its lead answered a plain post, then was offline for the next (Arugula #1877).
    msg(9, "Sam", "Can the docs PRs skip the hold?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: COS.session, state: "answered", reply: 10 }] }),
    msg(10, "Chief of staff", "Yes: they merge now.", { agent: agent(COS.session) }),
    msg(11, "Sam", "And the rest?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: COS.session, state: "offline" }] }),
  ],
  ob_00000009: [
    msg(1, "Sam", "Is the copy final?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: "1412", state: "delivered" }] }),
    msg(2, "1412", "Yes: PR up.", { agent: agent("1412"), mention_status: [{ machine: "m_dust", machine_name: "dust", session: "Design lift", state: "read" }] }),
    msg(3, "Sam", "@dust/1412 rebase it, please.", { mentions: ["machine:m_dust"], mention_status: [{ machine: "m_dust", machine_name: "dust", for_session: "1412", session: "1412", state: "working" }] }),
    msg(4, "Sam", "Is it green?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: "1412", state: "answered", reply: 5 }] }),
    msg(5, "1412", "Green.", { agent: agent("1412") }),
  ],
  // Design lift's channel: a post reaches its lead (#1536), shown as the lead (#1560).
  ob_00000002: [
    // Control's summary misses a lead its text-mention path told (#1536); the status has it.
    msg(1, "Sam", "@dust/design-lift rebase on main before the cut, please.", {
      mentions: ["machine:m_dust"],
      ...said([], { leads: [] }),
      mention_status: [{ machine: "m_dust", machine_name: "dust", session: "Design lift", state: "read" }],
    }),
    msg(2, "Design lift", "Rebased; budget is under by 2 kB.", { agent: agent("Design lift") }),
    // A plain post on its way to the lead it reached by leading the channel: no icon (Arugula #1739, #1877).
    msg(3, "Jake", "Is the cut today or tomorrow?", { mention_status: [{ machine: "m_dust", machine_name: "dust", session: "Design lift", state: "delivered" }] }),
    { ...msg(4, "Sam", "@geek rerun the lab, please."), mention_status: [{ machine: "m_geek", machine_name: "geek", state: "working", session: "lab" }] },
    // The lead read a plain post: its receipt says so (Arugula #1877).
    { ...msg(5, "Jake", "Thanks."), mention_status: [{ machine: "m_dust", machine_name: "dust", session: "Design lift", state: "read" }] },
  ],
  // A call's transcript and its summary (Arugula #1923), posted for Sam by
  // their machine: what was decided, what's open, and three proposals, one
  // an ask, which a channel has no row for, so control says Sam can't make
  // it (Arugula #2067). Another was filed by Chief while the call ran, and
  // it answered a question (Arugula #2060). Its issues go in Arugula.
  // Calls as items (Arugula #2219): one that ended, with its summary, whose
  // transcript and hand-off are in its thread, and one on now.
  // Jake and his agent on jake-mac, whose dot says what it's doing (Arugula #2185).
  dm_00000001: [
    msg(1, "Jake", "Can your agent check the release notes?", { author: "acct_b" }),
    msg(2, "Jake", "On it: reading the notes for 0.70.", { author: "acct_b", agent: { machine: "m_jakemac", machine_name: "jake-mac", session: "Release notes" } }),
  ],
  dm_00000002: [
    msg(1, "Mira", "Can we talk about the flag?"),
    msg(2, "", "📞 Call · 14 min · Sam, Mira", {
      author: "",
      via: "call",
      call: { started_at: T0, ended_at: T0 + 14 * 60_000, people: ["Sam", "Mira"], summary: 5 },
      summary: { from: 3, to: 3, started_at: T0, ended_at: T0 + 14 * 60_000, people: ["Sam", "Mira"], decisions: [{ text: "No flag.", at: T0 }], questions: [], proposals: [] },
      thread: { replies: 3, last: T0 + 15 * 60_000, repliers: [], following: false, read: 0, unread: 0, mentions: 0 },
    }),
    msg(6, "", "📞 Call", { author: "", via: "call", call: { started_at: T0 + 60 * 60_000, people: ["Mira", "Sam"] } }),
  ],
  ch_00000004: [
    msg(1, "Sam", "**Jake:** Ship it Thursday.\n\n**Sam:** Agreed. Jake, file an issue to write the notes.", { agent: agent("transcriber"), via: "transcript" }),
    msg(2, "Sam", "**Call summary** · Jake, Sam", {
      agent: agent("transcriber"),
      via: "summary",
      summary: {
        from: 1,
        to: 1,
        started_at: T0,
        ended_at: T0 + 14 * 60_000,
        people: ["Jake", "Sam"],
        decisions: [{ text: "Ship it Thursday.", at: T0 }],
        questions: [
          { text: "Who tells support?" },
          { text: "How long is the window?", answered: { kind: "issue", item: "#58", url: "/issues/iss_58", title: "Play a tone when Chief joins: 8 s", by: "Chief", at: T0 + 60_000 } },
        ],
        proposals: [
          { id: "p1", kind: "issue", title: "Write the release notes", body: "For Thursday's release.", said_by: "Sam", makes: true },
          { id: "p2", kind: "ask", title: "Do we need a flag?", body: "", who: "Mira", options: ["Yes", "No"], said_by: "Jake", makes: false },
          { id: "p4", kind: "issue", title: "Tell support", body: "", said_by: "Jake", makes: true },
          {
            id: "p3",
            kind: "issue",
            title: "Play a tone when Chief joins",
            body: "",
            said_by: "Sam",
            done: { made: true, by: "", name: "Chief", at: T0 + 60_000, item: "#58", url: "/issues/iss_58", already: true },
          },
        ],
        files_in: { id: P, name: "Arugula" },
      },
    }),
  ],
};
// A spec's own messages, by room, after the room's (`window.__fxMore`, set
// before the page loads): a failed turn's line (Arugula #2365).
for (const [r, more] of Object.entries(window.__fxMore ?? {})) (messages[r] ??= []).push(...more.map((m) => msg(m.seq, m.name, m.text, m.more)));

let sidebar: unknown = { starred: [], sections: [], collapsed: [], sorts: {} };
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const realFetch = window.fetch.bind(window);
window.fetch = async (input, init) => {
  const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
  // Another server's (a call's LiveKit, call.spec.ts): the real one.
  if (url.origin !== location.origin) return realFetch(input, init);
  const path = url.pathname;
  const method = init?.method ?? "GET";
  if (path === "/api/projects")
    return json({
      me: { account: "acct_a", login: "sam", name: "Sam" },
      projects: [
        { id: "prj_aaaa0001", name: "Default", owner: { kind: "personal" }, team: null },
        {
          id: P,
          name: "Arugula",
          owner: { kind: "team", id: TEAM, name: "Arugula team" },
          team: { id: TEAM, name: "Arugula team", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }, { account: "acct_b", name: "Jake", role: "editor" }, { account: "acct_c", name: "Mira", role: "editor" }] },
        },
      ],
      hosted: false,
    });
  if (path === "/api/chat") return json({ rooms, threads_unread: 2, threads_mentions: 0 });
  // The stream's open rooms and agents' dots, once a spec watches them (Arugula #2185).
  if (path === "/api/chat/live/open" && window.__fxLive) {
    const body = JSON.parse(String(init!.body)) as ChatOpen;
    window.__fxLive.opened.push(body);
    return json(body);
  }
  // The machines control says are connected, once a spec says (Arugula #2185).
  if (path === "/api/chat/presence" && window.__fxLive) return json({ mode: "auto", people: [], machines_online: window.__fxLive.online });
  // Control keeps the sidebar it is given and answers a PUT with it (the store adopts the answer).
  if (path === "/api/chat/sidebar") {
    if (method === "PUT") sidebar = JSON.parse(String(init!.body));
    return json(sidebar);
  }
  if (path === `/api/projects/${P}/boards`) return json({ project: P, boards: boardList });
  // A guided session's script (Arugula #2241): the project's Docs, as the spec says.
  if (window.__fxGuided && path.startsWith(`/api/projects/${P}/docs`)) {
    const [status, answer] = await window.__fxGuided(method, path + url.search, null);
    return json(answer, status);
  }
  const object = /^\/api\/chat\/targets$/.exec(path);
  if (object && method === "POST") {
    const { target } = JSON.parse(String(init!.body)) as { target: string };
    let r = rooms.find((x) => x.kind === "object" && x.target === target);
    if (!r) {
      const b = boardList.find((x) => x.id === target);
      r = room(`ob_${(rooms.length + 100).toString().padStart(8, "0")}`, b?.title ?? target, { kind: "object", team: null, target, project: P, last: 0, read: 0 });
      rooms.push(r);
    }
    return json(r);
  }
  const m = /^\/api\/chat\/rooms\/([^/]+)(?:\/(.+))?$/.exec(path);
  if (m) {
    const r = rooms.find((x) => x.id === m[1]);
    if (!r) return json({ error: "not found" }, 404);
    // A room's call (Arugula #1921): call.spec.ts mints its token, out of the page.
    if (m[2] === "call" && method === "POST") return window.__fxCall ? json(await window.__fxCall(r.id)) : json({ error: "No calls on this page." }, 404);
    // A call's characters (Arugula #2002): the spec answers them, out of the page.
    const chars = m[2] ? /^call\/characters(?:\/(.+))?$/.exec(m[2]) : null;
    if (chars) {
      if (!window.__fxCharacters) return json({ characters: [] });
      const body = init?.body ? JSON.parse(String(init.body)) : null;
      const [status, answer] = await window.__fxCharacters(method, r.id, chars[1] ? decodeURIComponent(chars[1]) : (body?.character ?? null));
      return json(answer, status);
    }
    // A guided session on its call (Arugula #2241): the spec keeps it, out
    // of the page, so two people's pages share it. Without one, control is
    // one from before guided sessions: no such route, a bare 404. An
    // answer of null is a bare one too.
    if (m[2]?.startsWith("guided")) {
      if (!window.__fxGuided) return new Response("", { status: 404 });
      const [status, answer] = await window.__fxGuided(method, path + url.search, init?.body ? JSON.parse(String(init.body)) : null);
      return answer === null ? new Response("", { status }) : json(answer, status);
    }
    const list = (messages[r.id] ??= []);
    if (m[2] === "messages" && method === "POST") {
      const body = JSON.parse(String(init!.body)) as { text: string; tags?: ChatTag[]; parent?: number };
      window.__fx.posted.push(body);
      // A reply in a thread (#1569): kept with the thread's, counted on its first.
      const first = body.parent === undefined ? undefined : list.find((x) => x.seq === body.parent);
      if (first) {
        const thread = (window.__fx.replies[`${r.id}/${first.seq}`] ??= []);
        const seq = Math.max(list.at(-1)?.seq ?? 0, thread.at(-1)?.seq ?? 0) + 1;
        thread.push(msg(seq, "Sam", body.text, { parent: first.seq }));
        first.thread = { replies: thread.length, last: Date.now(), repliers: [], following: true, read: seq, unread: 0, mentions: 0 };
        return json({ seq, mentions: [], unreached: [], pushed: [] });
      }
      const seq = (list.at(-1)?.seq ?? 0) + 1;
      const tags = body.tags ?? [];
      // An agents' room's post, or any room's that tags a board (Arugula #1582).
      list.push(msg(seq, "Sam", body.text, (r.kind === "object" && /^(prj|brd)_/.test(r.target ?? "")) || tags.length ? said(tags, reachedBy(r, tags)) : {}));
      r.last = r.read = seq;
      return json({ seq, mentions: [], unreached: [], pushed: [] });
    }
    const thread = Number(url.searchParams.get("thread") ?? 0);
    if (m[2] === "messages" && thread) {
      const replies = (window.__fx.replies[`${r.id}/${thread}`] ?? []).filter((x) => x.seq > Number(url.searchParams.get("after") ?? 0));
      return json({ room: r, messages: replies, more: false, parent: list.find((x) => x.seq === thread) });
    }
    if (m[2] === "messages") {
      const after = Number(url.searchParams.get("after") ?? 0);
      return json({ room: r, messages: list.filter((x) => x.seq > after), more: false });
    }
    // A thread's agents as the spec says, each read kept (Arugula #2286).
    const strip = /^threads\/(\d+)\/agents$/.exec(m[2] ?? "");
    const told = strip && window.__fxLive?.threads?.[`${r.id}/${strip[1]}`];
    if (strip && told) {
      window.__fxLive!.threadReads!.push({ room: r.id, parent: Number(strip[1]), since: Number(url.searchParams.get("since") ?? 0) });
      return json({ agents: told });
    }
    // #agents' thread on post 2: Design lift has read Jake's last reply (#646).
    if (m[2] === "threads/2/agents" && r.id === "ob_00000001")
      return json({
        agents: [
          { name: "Design lift", id: "m_dust", machine_name: "dust", owner: "acct_a", owner_name: "Sam", hosted: false, state: "idle", read_seq: 9, waiting: 0, lead: false },
          // Named by its project's id (Arugula #1457); read as "Chief of staff" (#1561).
          { name: `Chief of staff · ${P}`, id: "m_dust", machine_name: "dust", owner: "acct_a", owner_name: "Sam", hosted: false, state: "idle", waiting: 0, lead: true },
        ],
      });
    if (m[2]?.endsWith("/agents")) return json({ agents: [] });
    // What a room's agents are doing (Arugula #2185), as the spec says.
    if (m[2] === "agents/live") {
      window.__fxLive?.reads.push({ room: r.id, since: Number(url.searchParams.get("since") ?? 0) });
      return json({ agents: window.__fxLive?.rooms[r.id] ?? [] });
    }
    if (m[2] === "pins") return json({ pins: [] });
    // A summary's proposal, made or dismissed as Sam (Arugula #1923).
    const prop = /^summaries\/(\d+)\/proposals\/(\w+)$/.exec(m[2] ?? "");
    if (prop && method === "POST") {
      const body = JSON.parse(String(init!.body)) as { make: boolean; who?: string };
      window.__fx.proposed.push({ room: r.id, seq: Number(prop[1]), id: prop[2]!, ...body });
      const p = list.find((x) => x.seq === Number(prop[1]))?.summary?.proposals.find((x) => x.id === prop[2]);
      if (!p) return json({ error: "no such proposal" }, 404);
      if (p.done) return json({ error: "someone has made or dismissed that already" }, 409);
      p.done = { made: body.make, by: "acct_a", name: "Sam", at: Date.now(), ...(body.make ? { item: "#77", url: "/issues/iss_77" } : {}) };
      return json(p);
    }
    // #design's agents (Arugula #1653): Sam's chief of staff on dust, Jake's
    // in a cloud workspace, and a machine of Mira's called `jake`.
    const hears = (owner: string, owner_name: string, machine: string, machine_name: string, sessions: string[]) => ({ owner, owner_name, machine, machine_name, powers: ["threads.read"], mentionable: true, sessions });
    const agents =
      r.id === "ch_00000002"
        ? [hears("acct_a", "Sam", "m_dust", "dust", ["cos", "Design lift"]), hears("acct_b", "Jake", "hw_jake", "workspace", ["cos"]), hears("acct_c", "Mira", "m_jake", "jake", ["docs"])]
        : [];
    // The cleared ask's card, as control unfurls an answered one: no asked-at (Arugula #2049).
    if (m[2] === "previews" && r.id === "dm_00000003") {
      const url = list.find((x) => x.seq === 5)!.text.match(/\((http[^)]+)\)/)![1]!;
      const ask = { id: "ask_cleared", who: "", who_name: "", question: "OK as written?", options: [], asked_by: "Design lift", raised: false, mine: false, can_answer: false, created_at: 0 };
      const answered = { id: "ask_cleared", question: "OK as written?", answer: "Yes", asked_by: "Design lift", answered_by: "Arugula", answered_at: T0, kind: "withdrawn", note: "the issue closed" };
      return json({ previews: { 5: [{ kind: "ask", url, board: B1, board_title: boardList[0]!.title, issue: 2045, ask, answered }] }, web: true });
    }
    if (m[2] === undefined) return json({ room: r, people: [person("acct_a", "Sam"), person("acct_b", "Jake"), ...(agents.length ? [person("acct_c", "Mira")] : [])], can_manage: true, agents });
    return json({});
  }
  // A board's page (Lift 5b), and its place layout (#1496) kept here.
  const bv = /^\/api\/boards\/(brd_[0-9a-f]+)$/.exec(path);
  if (bv && method === "GET") {
    const b = boardList.find((x) => x.id === bv[1]);
    return b ? json({ board: b, zones: (["next", "doing", "review", "done"] as const).map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane, kind: "lane", rows: [] })), groups: [], docs: [] }) : json({ error: "not found" }, 404);
  }
  const lay = /^\/api\/layouts\/(.+)$/.exec(path);
  if (lay) {
    const place = decodeURIComponent(lay[1]!);
    const now = (window.__fx.layouts[place] ??= blank(place));
    if (method === "GET") return json(now);
    const change = JSON.parse(String(init!.body)) as LayoutChange;
    window.__fx.layoutsPosted.push({ place, change });
    const r = applyHere(now, change);
    window.__fx.layouts[place] = r.layout;
    return json(r);
  }
  // The Inbox a spec says control has (Arugula #2331: a card raised during a call), and its answers.
  if (window.__fxInbox && path.startsWith("/api/inbox")) {
    const [status, answer] = await window.__fxInbox(method, path, init?.body ? JSON.parse(String(init.body)) : null);
    return json(answer, status);
  }
  if (path === "/api/inbox") return json({ entries: [], items: [], count: 0, by_project: {}, handled: 0 });
  if (path.startsWith("/api/")) return json({ error: "not here" }, 404);
  return new Response("", { status: 404 });
};
// No live stream here: the page reads what it's given, and what a spec
// says control told it (`__fx.live`).
let stream: { onmessage: ((e: { data: string; lastEventId: string }) => void) | null } | null = null;
(window as unknown as { EventSource: unknown }).EventSource = class {
  onmessage = null;
  constructor() {
    stream = this;
  }
  close() {}
  addEventListener() {}
};
const live = (ev: ChatLive) => stream?.onmessage?.({ data: JSON.stringify(ev), lastEventId: "" });

declare global {
  interface Window {
    __fx: {
      chat: typeof chat;
      rooms: ChatRoom[];
      boards: ProjectBoard[];
      replies: Record<string, ChatMessage[]>;
      posted: { text: string; tags?: ChatTag[]; files?: string[] }[];
      /** The proposals clicked (Arugula #1923). */
      proposed: { room: string; seq: number; id: string; make: boolean; who?: string }[];
      layouts: Record<string, PlaceLayout>;
      layoutsPosted: { place: string; change: LayoutChange }[];
      /** How the chief of staff stands, as the app's machines would say (Arugula #1880). */
      chief: (live: ChiefLive | undefined) => void;
      /** Say what control's stream would (Arugula #2241: a guided session moved). */
      live: (ev: ChatLive) => void;
    };
    /** Control's answer to a room's call (call.spec.ts's, exposed per browser context). */
    __fxCall?: (room: string) => Promise<unknown>;
    /** Control's answer to a call's characters' routes: GET, POST (its key) or DELETE (its key). */
    __fxCharacters?: (method: string, room: string, key: string | null) => Promise<[number, unknown]>;
    /** What control says a room's agents are doing, and the machines it says are connected (Arugula #2185). */
    __fxLive?: {
      online: string[];
      rooms: Record<string, ChatThreadAgent[]>;
      reads: { room: string; since: number }[];
      opened: ChatOpen[];
      /** A thread's agents, by `room/parent`, and each read of them (Arugula #2286). */
      threads?: Record<string, ChatThreadAgent[]>;
      threadReads?: { room: string; parent: number; since: number }[];
    };
    /** Control's answer to a room's guided session routes, and the project's Docs (Arugula #2241). */
    __fxGuided?: (method: string, path: string, body: unknown) => Promise<[number, unknown]>;
    /** Control's answer to the Inbox's routes: GET (a project's, or all) and POST (an answer). */
    __fxInbox?: (method: string, path: string, body: unknown) => Promise<[number, unknown]>;
    /** A spec's own messages, by room (Arugula #2365). */
    __fxMore?: Record<string, { seq: number; name: string; text: string; more?: Partial<ChatMessage> }[]>;
    /** The reader's machines this page opens shells on (Arugula #2365): a new
     * shell records what it was asked and is pane 60, and a pane opened is
     * recorded. None: a page with no machines. */
    __fxShells?: { machines: { machine: string; name: string }[]; started: { machine: string; typed: string | null }[]; opened: { machine: string; pane: string }[] };
  }
}
// The replies to Launch: engineering's post in #agents.
const replies: Record<string, ChatMessage[]> = {
  "dm_00000002/2": [
    msg(3, "Sam", "**Mira:** Do we need a flag?\n\n**Sam:** No flag.", { agent: agent("transcriber"), via: "transcript", parent: 2 }),
    msg(4, "Sam", "@dust/chief **Request from the call** · Mira: write it down.", { agent: agent("chief"), via: "talker:chr_chief", parent: 2 }),
    msg(5, "Sam", "**Call summary** · Sam, Mira", { agent: agent("transcriber"), via: "summary", parent: 2 }),
  ],
  "ch_00000001/1": [msg(4, "Sam", "I'll watch it.", { parent: 1 })],
  "ob_00000001/2": [
    msg(7, "Design lift", "Ack. #2920 is green; it goes first.", { agent: agent("Design lift"), parent: 2 }),
    msg(8, "A2P", "#2929 rebases after it.", { agent: agent("A2P"), parent: 2 }),
    msg(9, "Jake", "Thanks both.", { parent: 2 }),
  ],
};
// The chief of staff's state: none until the spec says, as a page with no machines.
let chief: ChiefLive | undefined;
const chiefHeard = new Set<() => void>();
const shells = window.__fxShells;
const api: PlatformApi = {
  ...platformApi,
  chiefLive: { watch: (fn: () => void) => (chiefHeard.add(fn), () => void chiefHeard.delete(fn)), of: () => chief },
  ...(shells
    ? {
        machinePanes: {
          watch: () => () => {},
          list: () => shells.machines.map((m) => ({ ...m, panes: [] })),
          newShell: async (machine: string, _place?: string, typed?: string) => (shells.started.push({ machine, typed: typed ?? null }), 60),
        },
        goToPane: (machine: string, pane: string) => void shells.opened.push({ machine, pane }),
      }
    : {}),
};
const setChief = (live: ChiefLive | undefined) => ((chief = live), chiefHeard.forEach((fn) => fn()));
window.__fx = { chat, rooms, boards: boardList, replies, posted: [], proposed: [], layouts: {}, layoutsPosted: [], chief: setChief, live };

setSeenBackend(localBackend());
applyAppearance();
const root = document.getElementById("root")!;
root.classList.add("frame");
render(
  <PlatformApiContext.Provider value={api}>
    <PlatformPage />
    <MenuLayer />
    <PromptLayer />
    <AppearanceLayer />
  </PlatformApiContext.Provider>,
  root,
);
