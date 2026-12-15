// The fixture page for a project's issue as a block (Arugula #1629): the
// shell's NativeIssueBlock as the machine's owner reads it through the
// daemon, and the compact view as a writer reads it, from plain data, so
// native-issue.spec.ts needs no daemon or control.

import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/buttons.css";
import "../src/shell/block-chrome.css";
import { apply as applyAppearance } from "../src/shared/appearance";
import type { Client } from "../src/shell/client";
import type { ChatRoom, NativeIssue } from "../src/shared/proto";
import { NativeIssueBlock, type NativeIssueState } from "../src/shell/blocks/native-issue";
import { IssueApiContext, IssueView, type IssueApi } from "../src/shared/issues/view";
import { ItemBlock } from "../src/shared/ui/item-block";

const issue: NativeIssue = {
  id: "iss_fixture1",
  project: "prj_fixture",
  number: 1629,
  title: "Forge blocks need a design lift",
  body: "Every forge-type surface, inventoried first.",
  state: "open",
  close_reason: null,
  author: "acc_ada",
  agent: null,
  labels: ["design-lift", "ux"],
  assignees: ["acc_ada"],
  github: null,
  created_at: Date.now() - 3_600_000,
  updated_at: Date.now() - 60_000,
  closed_at: null,
};

const s: NativeIssueState = { kind: "issue", native: true, pin: { kind: "issue", global_id: issue.id } as NativeIssueState["pin"], number: issue.number, read: true, read_ms: Date.now(), error: null, loading: false };
const client = { request: async () => ({ ok: true, json: async () => ({ issue, number: issue.number, project: issue.project, title: issue.title }) }) } as unknown as Client;

const api: IssueApi = {
  get: async () => issue,
  events: async () => [],
  change: () => Promise.reject(new Error("not here")),
  thread: () => new Promise(() => {}),
  known: () => issue,
  all: () => [issue],
};
const place = { project: issue.project, members: [{ account: "acc_ada", name: "Ada" }], writer: true };

// `#call` (call-hosts.spec.ts, Arugula #1921): only the issue's page, its
// thread a room control says the reader may call in, with one person on it
// and a character (Arugula #2016).
const callRoom = {
  id: "ob_call",
  kind: "object",
  team: null,
  name: `#${issue.number}`,
  machine: null,
  machine_name: null,
  target: issue.id,
  project: issue.project,
  with: null,
  others: [],
  private: false,
  last: 0,
  read: 0,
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
  topic_writable: false,
  staff: false,
  call: { people: ["acc_ada"], characters: ["chr_chief"], names: ["Ada", "Chief"] },
} as ChatRoom;

applyAppearance();
if (location.hash === "#call")
  render(
    <main style="max-width:760px;margin:24px auto">
      <IssueApiContext.Provider value={{ ...api, thread: async () => callRoom }}>
        <IssueView id={issue.id} place={place} />
      </IssueApiContext.Provider>
    </main>,
    document.getElementById("root")!,
  );
else render(
  <main style="display:grid;gap:24px;max-width:760px;margin:24px auto">
    <div data-fixture="owner" style="height:520px">
      <NativeIssueBlock client={client} block={1} s={s} refresh={() => {}} />
    </div>
    <div data-fixture="writer" style="height:520px">
      <div class="issue-block">
        <ItemBlock kind="issue" number={issue.number} title={issue.title} state="open" source={{ kind: "arugula", live: "following" }} />
        <IssueApiContext.Provider value={api}>
          <IssueView id={issue.id} place={place} compact />
        </IssueApiContext.Provider>
      </div>
    </div>
  </main>,
  document.getElementById("root")!,
);
