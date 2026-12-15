// Chat's alerts (#114): the words that notify you in chat as if you were
// mentioned, a part of Settings › You's Notifications (Arugula #1320);
// whether you have chat at all, in You's Preferences (Arugula #2191: on
// unless you turn it off); and a team's Chat, in the team's settings (UI
// audit #168, Arugula #897): whether `@channel` and `@here` and a
// channel's topic are for its owners only, which its owners switch.
// Control keeps them all (`/api/chat/keywords`, `/api/flags`,
// `/api/chat/teams/{team}/settings`).

import { useEffect, useState } from "preact/hooks";
import { chat } from "../../shared/chat-store";
import type { ChatTeamSettings } from "../../shared/proto";
import { keywords, setKeywords, setTeamSettings, teamSettings } from "../../shared/chat/alerts";
import type { LabsFlags } from "../../shared/ui/labs-flags";
import { useSubscribe } from "../../shared/ui/hooks";
import { LoadFailed, Section } from "../../shared/ui/settings-section";
import { some } from "./summary";
import { hubCall } from "./teams";

function Words({ words, setWords }: { words: string[]; setWords: (w: string[]) => void }) {
  const [draft, setDraft] = useState("");
  const [err, setErr] = useState("");
  const save = async (next: string[]) => {
    setErr("");
    try {
      setWords((await setKeywords(next)).words);
    } catch (e) {
      setErr((e as Error).message);
    }
  };
  return (
    <>
      <ul class="platform-list settings-rows" data-chat-keywords>
        {words.map((w) => (
          <li key={w}>
            <b>{w}</b>
            <button class="secondary small" data-chat-keyword-remove={w} onClick={() => void save(words.filter((x) => x !== w))}>
              Remove
            </button>
          </li>
        ))}
        {!words.length && <li class="dim">None yet.</li>}
      </ul>
      <form
        class="settings-add"
        onSubmit={(e) => {
          e.preventDefault();
          if (!draft.trim()) return;
          void save([...words, draft]).then(() => setDraft(""));
        }}
      >
        <input
          class="field"
          value={draft}
          aria-label="A word or phrase to be notified of"
          placeholder="deploy failed"
          maxLength={60}
          data-chat-keyword-input
          onInput={(e) => setDraft((e.target as HTMLInputElement).value)}
        />
        <button class="primary" type="submit" data-chat-keyword-add>
          Add
        </button>
      </form>
      {err ? <p class="control-error">{err}</p> : null}
    </>
  );
}

/** What the list says of a team's chat: what only its owners may do. */
function ownersOnlySummary(s: ChatTeamSettings): string {
  if (!s.broadcast_owners && !s.topic_owners) return "Everyone may @channel and set topics";
  return `Owners only: ${[s.broadcast_owners && "@channel", s.topic_owners && "topics"].filter(Boolean).join(" and ")}`;
}

function OwnersOnly({
  team,
  name,
  s,
  setS,
  setErr,
  owner,
}: {
  team: string;
  name: string;
  s: ChatTeamSettings;
  setS: (s: ChatTeamSettings) => void;
  setErr: (e: string) => void;
  owner: boolean;
}) {
  // The two switches are one record on the server: each sends both.
  const flip = (change: Partial<ChatTeamSettings>) => void setTeamSettings(team, { ...s, ...change }).then(setS, (e: Error) => setErr(e.message));
  return (
    <>
      <label class="settings-switch">
        <input
          type="checkbox"
          role="switch"
          class="sw-switch"
          data-chat-owners-only={team}
          checked={s.broadcast_owners}
          disabled={!owner}
          onChange={() => flip({ broadcast_owners: !s.broadcast_owners })}
        />
        <span>Only {name}'s owners may use @channel and @here</span>
      </label>
      <label class="settings-switch">
        <input
          type="checkbox"
          role="switch"
          class="sw-switch"
          data-chat-topic-owners={team}
          checked={s.topic_owners}
          disabled={!owner}
          onChange={() => flip({ topic_owners: !s.topic_owners })}
        />
        <span>Only {name}'s owners may set a channel's topic</span>
      </label>
    </>
  );
}

export function ChatAlerts() {
  useSubscribe((fn) => chat.subscribe(fn));
  // Only while chat is on for the account: the keywords are control's chat's.
  if (chat.on !== true) return null;
  return <Alerts />;
}

function Alerts() {
  const [words, setWords] = useState<string[] | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    keywords().then(
      (k) => setWords(k.words),
      (e: Error) => setErr(e.message),
    );
  }, []);
  if (words === null)
    return err ? (
      <Section id="chat-alerts" title="Words that notify you" summary="Couldn't load">
        <p class="control-error">{err}</p>
      </Section>
    ) : null;
  return (
    <Section
      id="chat-alerts"
      title="Words that notify you"
      summary={words.length ? some(words) : "No words"}
      count={words.length}
      more={<p class="dim">A word counts when a message has it whole, in any case: "deploy" doesn't match "redeployed". Rooms you muted stay quiet.</p>}
      hooks={{ "data-chat-alerts": "" }}
    >
      <Words words={words} setWords={setWords} />
    </Section>
  );
}

/** Your chat's on/off, as control keeps it (the platform's `chat::FLAG`,
 * set through `/api/flags`): your account's alone (Arugula #2191). Not a
 * Labs flag (native #203). Unset is on; a team's word counts for nobody. */
const CHAT = "chat";

/** Your chat (Arugula #2191): on unless you turned it off, everywhere,
 * personal projects included, and whatever your teams say. Off sets your
 * account's `chat` flag to false; on unsets it. A row of You's
 * Preferences. */
export function YourChat() {
  useSubscribe((fn) => chat.subscribe(fn));
  const [on, setOn] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  useEffect(() => {
    let live = true;
    hubCall<LabsFlags>("GET", "/api/flags").then(
      (f) => live && setOn(f.account[CHAT] !== false),
      () => live && setOn(null),
    );
    return () => void (live = false);
  }, []);
  // A hub that doesn't keep flags (or didn't answer): no switch to show.
  if (on === null) return null;
  const turn = async (to: boolean) => {
    setBusy(true);
    setErr("");
    try {
      const { flags } = await hubCall<{ flags: Record<string, boolean> }>("POST", "/api/flags", { name: CHAT, on: to ? null : false });
      setOn(flags[CHAT] !== false);
      void chat.check();
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <li data-your-chat>
      <label class="settings-switch">
        <input
          type="checkbox"
          role="switch"
          class="sw-switch"
          checked={on}
          disabled={busy}
          data-pref="chat"
          onChange={(e) => void turn(e.currentTarget.checked)}
        />
        <span>Chat</span>
      </label>
      <span class="dim">Channels, direct messages, your staff room, issues' comments and the threads on your machines' panes, in every project</span>
      {err ? <p class="control-error">{err}</p> : null}
    </li>
  );
}

/** A team's Chat (Arugula #897): who in it may notify a whole room, and
 * set a channel's topic, which every member reads and its owners switch.
 * Whether a person has chat is theirs, in You's Preferences (Arugula
 * #2191): a team has no switch for it. */
export function TeamChat({ team, name, role }: { team: string; name: string; role: string | undefined }) {
  const [s, setS] = useState<ChatTeamSettings | null>(null);
  const [err, setErr] = useState("");
  const [again, setAgain] = useState(0);
  const owner = role === "owner";
  const who = name || "the team";
  useEffect(() => {
    let live = true;
    teamSettings(team).then(
      (v) => {
        if (!live) return;
        setS(v);
        setErr("");
      },
      (e: Error) => live && setErr(e.message),
    );
    return () => void (live = false);
  }, [team, again]);
  return (
    <Section
      id="team-chat"
      title="Chat"
      summary={s ? ownersOnlySummary(s) : err ? "Couldn't load" : undefined}
      lede={`Who in ${who} may notify a whole room or set a channel's topic.`}
      more={<p>Everyone in the team may notify a room and set a topic, until its owners turn the switches for those on. @channel notifies everyone in a room; @here, those active now. Each person turns their own chat on or off in Settings › You › Preferences.</p>}
      hooks={{ "data-team-chat": team }}
    >
      {s && <OwnersOnly team={team} name={who} s={s} setS={setS} setErr={setErr} owner={owner} />}
      {s && !owner ? <p class="dim">Its owners change these.</p> : null}
      {err ? s === null ? <LoadFailed err={err} retry={() => setAgain((n) => n + 1)} /> : <p class="control-error">{err}</p> : null}
    </Section>
  );
}
