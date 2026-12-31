// An owner's settings (Arugula #897): Settings' Team and billing scope
// (Arugula #1104), a team's at `/settings/team/:team`, Personal's at
// `/settings/team/personal` (they were `/t/:team/settings` and
// `/settings/personal`). Its sections, as every scope's are, in a flat
// list (and Teams on Personal's, for an account in none, #1825): Team name
// (its owners', Arugula #2435), Members, Machines (../settings/owner-machines), Chat (the team's
// chat on or off, and its owners-only switches), Calls (its owners' alone,
// ../settings/calls, Arugula #1924), Plan and billing, Project
// defaults (what every project starts with, its default project first) and
// Labs. Members
// and Machines change in place on control's word (aru-141), and Labs' flags
// are control's Teams panel's list (Arugula #1118), read and set through
// the app's host. What takes a passkey (making or removing an owner) is a
// ↗ row in place, opening control's page (#1106), until the single origin
// (aru-141).
//
// Project defaults opens with the default project, which only the owner's
// owners choose: one select and a Save, so a change isn't one click. Then
// a table: a row per key a project overrides, the owner's default first,
// then a column per project that isn't archived, sideways when it's wide
// with the key and the default kept in place. Every cell is a select, and
// a change is staged (../settings/overrides): a bar above the table counts
// them, Save sends one PUT each and says which failed, Cancel drops them,
// and leaving asks first. A team's viewers read it, and its editors read
// a row only its owners change (Allow shared characters, Arugula #1915).

import { useEffect, useState } from "preact/hooks";
import type { ProjectMember, SessionSettings } from "../../shared/proto";
import { platformFetch } from "../../shared/maintenance";
import { useSubscribe } from "../../shared/ui/hooks";
import { LoadFailed, Section } from "../../shared/ui/settings-section";
import { LabsFlagList, PUSHED, type LabsFlags } from "../../shared/ui/labs-flags";
import { Chip } from "../../shared/ui/state-chip";
import { ConfirmRemove } from "../../shared/ui/confirm";
import { CopyText } from "../../shared/ui/copy";
import { changesOwners, expiresIn, makeInvite, nextRoster, teamName, word, type MadeInvite, type Member, type PresignedInvite, type TeamRole } from "../../shared/team-roster";
import { Button } from "../../shared/kit/button";
import { names as pageNames } from "../links";
import { openNewTeam, TEAM_GIVES } from "../new-team";
import { go, pathOf, useHoldLeaving } from "../router";
import { runs, type HostedWorkspace } from "../runs";
import { controlOrigin, session, type PlatformProject } from "../session";
import { OwnerCalls } from "../settings/calls";
import { TeamChat } from "../settings/chat-alerts";
import { ControlRow, OwnerMachines } from "../settings/owner-machines";
import { PlanAndBilling } from "../settings/plan";
import { answerInvite, hubCall, reloadTeams, useTeams, type HubTeam, type InvitedTeam, type PersonInvite } from "../settings/teams";
import {
  ISSUE_HOMES,
  KEYS,
  OWNER,
  SHARED_CHARACTERS,
  SHARED_CHARACTERS_PROJECT,
  STALL_MINUTES,
  changes,
  choicesWith,
  defaultOf,
  infoOf,
  optionOf,
  ownerCell,
  ownerOf,
  ownOf,
  projectCell,
  send,
  settingOf,
  stage,
  valueOf,
  words,
  writes,
  type Cell,
  type EffectiveSetting,
  type Key,
  type Layers,
  type Staged,
  type Value,
  type Write,
} from "../settings/overrides";
import { joined, plural } from "../settings/summary";

/** A call to the platform: its JSON, or its `{error}` thrown, with the status. */
async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const r = await platformFetch(path, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const v = (await r.json().catch(() => ({}))) as { error?: string };
  if (!r.ok) throw Object.assign(new Error(v.error ?? `Request failed (${r.status})`), { status: r.status });
  return v as T;
}

const enc = encodeURIComponent;

/** The owner's projects that aren't archived, by name. */
function projectsOf(owner: string): PlatformProject[] {
  return session.projects.filter((p) => !p.archived && ownerOf(p).owner === owner).sort((a, b) => a.name.localeCompare(b.name));
}

/** The reader's role in the owner: Personal is theirs; a team's, as its
 * project says. */
function roleIn(owner: string): string | undefined {
  if (owner === "personal") return "owner";
  return session.projects.find((p) => p.team?.id === owner)?.team?.role;
}

export function OwnerSettings({ owner }: { owner: string }) {
  useSubscribe((fn) => session.subscribe(fn));
  const projects = projectsOf(owner);
  const team = owner === "personal" ? null : session.projects.find((p) => p.team?.id === owner)?.team ?? null;
  const name = owner === "personal" ? "Just you" : (team?.name ?? (projects[0] && ownerOf(projects[0]).name) ?? "Team");
  const role = roleIn(owner);
  if (owner !== "personal" && !team && projects.length === 0)
    return (
      <Section id="general" title="General" summary="Not one of yours">
        <p class="dim">That team isn't one of yours (or it's gone).</p>
      </Section>
    );
  return (
    <>
      {team && role === "owner" && <TeamName owner={owner} name={name} />}
      {team && <Members owner={owner} name={name} role={role} members={team.members} />}
      {/* First where there's no roster (Just you), where a person looks for New team… (Arugula #2335). */}
      <YourTeams personal={owner === "personal"} />
      <OwnerMachines owner={owner} name={name} role={role} />
      {team && <TeamChat team={owner} name={name} role={role} />}
      <OwnerCalls owner={owner} name={name} role={role} />
      <PlanAndBilling team={team ? owner : undefined} />
      <ProjectDefaults owner={owner} name={name} projects={projects} role={role} />
      <Labs owner={owner} name={name} />
    </>
  );
}

/** Team name (Arugula #2435), its owners': a new name in the team's next
 * version, on control's word (aru-141), as Members' changes are. Its
 * projects keep theirs, its default one too. A refusal says why under the
 * field. */
function TeamName({ owner, name }: { owner: string; name: string }) {
  const hub = useTeams();
  const t = hub && "teams" in hub ? hub.teams.find((x) => x.team === owner) : undefined;
  const now = t?.roster.name ?? name;
  const [to, setTo] = useState(now);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  useEffect(() => setTo(now), [now]);
  const n = teamName(to);
  const rename = async () => {
    if (!t || !n || n === now) return;
    setBusy(true);
    setErr("");
    try {
      const next = nextRoster(t.roster, (ms) => ms, n);
      await hubCall("POST", `/api/teams/${enc(t.team)}/roster`, { roster: { ...next, by: "", sig: "" } });
      reloadTeams();
      await session.load();
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Section id="team-name" title="Team name" summary={now} lede="Renames the team for everyone in it. Its projects keep their names." hooks={{ "data-team-name-section": owner }}>
      <form
        class="settings-add"
        aria-label="Team name"
        onSubmit={(e) => {
          e.preventDefault();
          void rename();
        }}
      >
        <input class="field" aria-label="Team name" value={to} maxLength={80} disabled={!t} data-team-name onInput={(e) => setTo(e.currentTarget.value)} />
        <button class="primary" type="submit" disabled={busy || !t || !n || n === now} data-team-rename>
          Rename
        </button>
      </form>
      {err && (
        <p class="control-error" role="alert" data-team-name-error>
          {err}
        </p>
      )}
      {hub && "err" in hub && <p class="control-error">{hub.err}</p>}
    </Section>
  );
}

/** Teams, on every owner's (Arugula #1709), under Members (#2335): New team…, for a
 * first team or another. For an account in none (#1825), on Just you:
 * `arugulad join` on a machine someone added to their team says it's in
 * already, but that puts the machine in the team, never the account
 * running it. Only an owner's invite does, so say so, with any team it
 * waits on. Invites to this account by login or email (Arugula #1830)
 * come first, each with Join and Decline. */
function YourTeams({ personal }: { personal: boolean }) {
  const hub = useTeams();
  const known = hub && !("err" in hub) ? hub : null;
  const none = !!known && known.teams.length === 0;
  const summary = known?.invited.length ? plural(known.invited.length, "invite") : known?.asked.length ? `${known.asked.length} waiting` : known ? (none ? "None" : plural(known.teams.length, "team")) : undefined;
  return (
    <Section id="teams" title="Teams" summary={summary} lede={none ? TEAM_GIVES : "Make another team for other people or work."} hooks={{ "data-teams": "", ...(none ? { "data-no-team": "" } : {}) }}>
      {known && known.invited.length > 0 && <TeamInvites invited={known.invited} />}
      {known?.asked.map((a) => (
        <p key={a.team} data-teams-asked={a.team}>
          Waiting for {a.owners.length ? a.owners.join(" or ") : "an owner"} to add you to <b>{a.name}</b>.
        </p>
      ))}
      <p>
        <Button onClick={() => openNewTeam()} data-teams-new>
          New team…
        </Button>
      </p>
      {none && personal && (
        <p class="dim">
          If <code>arugulad join</code> says a machine is already in a team, that team has the machine, not your account: ask one of its owners for an invite link, and open it here. Its machines and projects show up once you're in.
        </p>
      )}
    </Section>
  );
}

/** Invites to this account (Arugula #1830): Join puts them in at once and
 * opens the team's settings; Decline drops it. */
function TeamInvites({ invited }: { invited: InvitedTeam[] }) {
  const [busy, setBusy] = useState("");
  const [err, setErr] = useState("");
  const answer = async (i: InvitedTeam, join: boolean) => {
    setBusy(i.id);
    setErr("");
    try {
      await answerInvite(i.id, join);
      if (join) {
        await session.load();
        go(pathOf({ page: "settings", scope: "team", owner: i.team }, pageNames));
      }
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy("");
    }
  };
  return (
    <>
      <ul class="platform-list settings-rows" data-team-invites>
        {invited.map((i) => (
          <li key={i.id} data-team-invite={i.id}>
            <span>
              {i.by_name || "An owner"} invited you to <b>{i.name}</b> as {ROLE_A[i.role] ?? i.role}
            </span>
            <span class="dim">{expiresIn(i.expires)}</span>
            <span class="settings-row-act">
              <button class="primary small" disabled={!!busy} data-team-invite-join={i.id} onClick={() => void answer(i, true)}>
                Join
              </button>
              <button class="secondary small" disabled={!!busy} data-team-invite-decline={i.id} onClick={() => void answer(i, false)}>
                Decline
              </button>
            </span>
          </li>
        ))}
      </ul>
      {err && <p class="control-error">{err}</p>}
    </>
  );
}

const ROLE: Record<string, string> = { owner: "Owner", editor: "Editor", viewer: "Viewer" };
const ROLE_A: Record<string, string> = { owner: "an owner", editor: "an editor", viewer: "a viewer" };

/** Members: the roster. Its owners change it in place, on control's word
 * (aru-141): invite links, roles and removing someone, and who waits on an
 * Ask me first link. Making or removing an owner takes the owner's passkey,
 * which only control's page asks for (aru-078), so that's a ↗ row there
 * until the single origin (aru-141). */
function Members({ owner, name, role, members }: { owner: string; name: string; role: string | undefined; members: ProjectMember[] }) {
  const hub = useTeams();
  const t = hub && "teams" in hub ? hub.teams.find((x) => x.team === owner) : undefined;
  const names = t ? t.roster.members.map((m) => ({ account: m.account, name: t.names?.[m.account] ?? m.name, role: m.role })) : members;
  const here = role === "owner" && t?.role === "owner";
  return (
    <Section
      id="members"
      title="Members"
      summary={joined(plural(names.length, "person", "people"), plural(names.filter((m) => m.role === "owner").length, "owner"))}
      count={names.length}
      lede={`Who's in ${name}, and their role.`}
      hooks={{ "data-owner-members": owner }}
    >
      {here && t ? (
        <TeamRoster t={t} name={name} />
      ) : (
        <>
          <ul class="platform-list settings-rows">
            {names.map((m) => (
              <li key={m.account} data-owner-member={m.account}>
                <b>{m.name || m.account}</b>
                <Chip kind="tag">{ROLE[m.role] ?? m.role}</Chip>
              </li>
            ))}
          </ul>
          {role !== "owner" ? (
            <p class="dim">Its owners invite people and change roles.</p>
          ) : hub && "err" in hub ? (
            <p class="control-error">{hub.err}</p>
          ) : null}
        </>
      )}
    </Section>
  );
}

/** A team's roster as its owner changes it here. */
function TeamRoster({ t, name }: { t: HubTeam; name: string }) {
  const me = session.me?.account;
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState<Member | null>(null);
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setErr("");
    try {
      await f();
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  // The next version, on control's word. One that changes who the owners
  // are needs a passkey (DK7), which this page doesn't ask for.
  const change = (fn: (ms: Member[]) => Member[]) =>
    act(async () => {
      const next = nextRoster(t.roster, fn);
      if (changesOwners(next, t.roster)) throw new Error("Making or removing an owner is on your machines page.");
      await hubCall("POST", `/api/teams/${enc(t.team)}/roster`, { roster: { ...next, by: "", sig: "" } });
      reloadTeams();
      await session.load();
    });
  const who = (m: Member) => t.names?.[m.account] ?? m.name;
  return (
    <>
      <ul class="platform-list settings-rows" data-team-roster={t.team}>
        {t.roster.members.map((m) => (
          <li key={m.account} data-owner-member={m.account}>
            <b>
              {who(m)}
              {m.account === me ? " (you)" : ""}
            </b>
            <span class="settings-row-act">
              {m.role === "owner" || m.account === me ? (
                <Chip kind="tag">{ROLE[m.role] ?? m.role}</Chip>
              ) : (
                <>
                  <select
                    class="field"
                    value={m.role}
                    disabled={busy}
                    aria-label={`${who(m)}'s role`}
                    data-member-role={m.account}
                    onChange={(e) => {
                      const r = e.currentTarget.value as TeamRole;
                      void change((ms) => ms.map((x) => (x.account === m.account ? { ...x, role: r } : x)));
                    }}
                  >
                    <option value="editor">{ROLE.editor}</option>
                    <option value="viewer">{ROLE.viewer}</option>
                  </select>
                  <button class="secondary danger small" disabled={busy} data-remove-member={m.account} onClick={() => setRemoving(m)}>
                    Remove
                  </button>
                </>
              )}
            </span>
          </li>
        ))}
      </ul>
      {/* Kept on control's page until the single origin (aru-141). */}
      <ul class="platform-list settings-rows">
        <ControlRow href={`${controlOrigin()}/#teams`} label="Make someone an owner, or remove an owner" why="It takes your passkey, on your machines page" hook="owners" />
      </ul>
      <Waiting t={t} busy={busy} act={act} change={change} />
      <Invites t={t} name={name} />
      <InvitePerson t={t} name={name} />
      {err && <p class="control-error">{err}</p>}
      {removing && (
        <ConfirmRemove
          title={`Remove ${who(removing)} from ${name}?`}
          cancel={() => setRemoving(null)}
          go={() => {
            const gone = removing.account;
            setRemoving(null);
            void change((ms) => ms.filter((x) => x.account !== gone));
          }}
        >
          <p>They lose the team's machines at once. To come back, they need a new invite.</p>
        </ConfirmRemove>
      )}
    </>
  );
}

/** Who used an Ask me first link and waits for an owner's yes. Letting in
 * someone the link makes an owner changes who the owners are, so that one
 * is control's page's. */
function Waiting({ t, busy, act, change }: { t: HubTeam; busy: boolean; act: (f: () => Promise<unknown>) => Promise<void>; change: (fn: (ms: Member[]) => Member[]) => Promise<void> }) {
  const waiting = t.requests ?? [];
  if (!waiting.length) return null;
  return (
    <>
      <h3>Waiting to join</h3>
      <ul class="platform-list settings-rows" data-team-waiting={t.team}>
        {waiting.map((q) => (
          <li key={q.account} data-team-request={q.account}>
            <b>{q.name}</b>
            <span class="dim">as {ROLE[q.invite.role] ?? q.invite.role}</span>
            <span class="settings-row-act">
              {q.invite.role !== "owner" && (
                <button
                  class="primary small"
                  disabled={busy}
                  data-admit={q.account}
                  onClick={() =>
                    void change((ms) => [...ms.filter((m) => m.account !== q.account), { account: q.account, root: q.root, role: q.invite.role, name: word(q.name) }])
                  }
                >
                  Let in
                </button>
              )}
              <button
                class="secondary danger small"
                disabled={busy}
                data-reject={q.account}
                onClick={() =>
                  void act(async () => {
                    await hubCall("POST", `/api/teams/${enc(t.team)}/requests/${enc(q.account)}/reject`, {});
                    reloadTeams();
                  })
                }
              >
                Turn down
              </button>
            </span>
          </li>
        ))}
      </ul>
    </>
  );
}

/** Make an invite link, and the one-click links nobody has used yet, each
 * with Revoke. A link opens on control's page, which signs its person in;
 * its one-time key is only in the link, so a link can be copied only when
 * it's made. An owner invite asks first and is let in on control's page. */
function Invites({ t, name }: { t: HubTeam; name: string }) {
  const [role, setRole] = useState<TeamRole>("editor");
  const [askFirst, setAskFirst] = useState(false);
  const [made, setMade] = useState<MadeInvite | null>(null);
  const [unused, setUnused] = useState<PresignedInvite[]>([]);
  const [reload, setReload] = useState(0);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const base = `/api/teams/${enc(t.team)}`;
  useEffect(() => {
    let live = true;
    hubCall<{ invites: PresignedInvite[] }>("GET", `${base}/presigned`).then(
      (v) => live && setUnused(v.invites),
      () => live && setUnused([]),
    );
    return () => void (live = false);
  }, [base, t.roster.version, t.locked, made, reload]);
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setErr("");
    try {
      await f();
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <h3>Invite</h3>
      <form
        class="settings-add"
        data-invite={t.team}
        onSubmit={(e) => {
          e.preventDefault();
          void act(async () => setMade(await makeInvite({ team: t.team, role, askFirst, origin: controlOrigin(), post: (path, body) => hubCall("POST", path, body) })));
        }}
      >
        <label class="settings-field">
          Role
          <select class="field" value={role} data-invite-role={t.team} onChange={(e) => setRole(e.currentTarget.value as TeamRole)}>
            <option value="editor">{ROLE.editor}</option>
            <option value="viewer">{ROLE.viewer}</option>
          </select>
        </label>
        <label class="settings-field" title="Each person waits for an owner's yes">
          <input type="checkbox" checked={askFirst} data-invite-ask-first onChange={(e) => setAskFirst(e.currentTarget.checked)} /> Ask me first
        </label>
        <button class="primary" disabled={busy || t.locked} data-invite-make>
          Make a link
        </button>
      </form>
      {t.locked && <p class="dim">{name} is locked: unlock it on your machines page to invite people.</p>}
      {made && (
        <p data-invite-made>
          {made.why ? `${made.why}, so this link asks you first. ` : ""}
          {made.asks
            ? "Anyone with this link can ask to join (for a week); you approve each:"
            : "One person can join with this link, within a day, and you're told when they do. Send it only to them:"}
          <CopyText text={made.link} share data-invite-link />
        </p>
      )}
      {unused.length > 0 && (
        <>
          <p class="dim">One-click links nobody has used yet:</p>
          <ul class="platform-list settings-rows" data-presigned-list>
            {unused.map((i) => (
              <li key={i.key} data-presigned={i.key}>
                <span>
                  For {ROLE[i.role] ?? i.role}
                  {i.by === session.me?.account ? "" : `, from ${i.by_name}`}
                </span>
                <span class="dim">{expiresIn(i.expires)}</span>
                <span class="settings-row-act">
                  <button
                    class="secondary danger small"
                    disabled={busy}
                    data-cancel-presigned={i.key}
                    title="Nobody can join with this link any more"
                    onClick={() =>
                      void act(async () => {
                        // Already gone is gone.
                        await hubCall("DELETE", `${base}/presigned/${enc(i.key)}`).catch((e: { status?: number }) => {
                          if (e.status !== 404) throw e;
                        });
                        setReload((n) => n + 1);
                      })
                    }
                  >
                    Revoke
                  </button>
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      {err && <p class="control-error">{err}</p>}
    </>
  );
}

/** Invite a person by GitHub login or email (Arugula #1830): they see it
 * in the app, in Settings and Needs you, and join in one click; one with
 * no account yet sees it once they sign up with that login or address.
 * Below, the invites nobody has answered, each with Revoke. */
function InvitePerson({ t, name }: { t: HubTeam; name: string }) {
  const [to, setTo] = useState("");
  const [role, setRole] = useState<TeamRole>("editor");
  const [pending, setPending] = useState<PersonInvite[]>([]);
  const [reload, setReload] = useState(0);
  const [sent, setSent] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const base = `/api/teams/${enc(t.team)}/person-invites`;
  useEffect(() => {
    let live = true;
    hubCall<{ invites: PersonInvite[] }>("GET", base).then(
      (v) => live && setPending(v.invites ?? []),
      () => live && setPending([]),
    );
    return () => void (live = false);
  }, [base, t.roster.version, t.locked, reload]);
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setErr("");
    try {
      await f();
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <h3>Invite a person</h3>
      <form
        class="settings-add"
        data-invite-person={t.team}
        onSubmit={(e) => {
          e.preventDefault();
          const who = to.trim();
          if (!who) return;
          void act(async () => {
            await hubCall("POST", base, { to: who, role });
            setSent(who);
            setTo("");
            setReload((n) => n + 1);
          });
        }}
      >
        <label class="settings-field">
          GitHub login or email
          <input class="field" value={to} placeholder="octocat or sam@example.com" autoComplete="off" spellcheck={false} data-invite-person-to onInput={(e) => setTo(e.currentTarget.value)} />
        </label>
        <label class="settings-field">
          Role
          <select class="field" value={role} data-invite-person-role onChange={(e) => setRole(e.currentTarget.value as TeamRole)}>
            <option value="editor">{ROLE.editor}</option>
            <option value="viewer">{ROLE.viewer}</option>
          </select>
        </label>
        <button class="primary" disabled={busy || t.locked || !to.trim()} data-invite-person-send>
          Invite
        </button>
      </form>
      {sent && (
        <p class="dim" data-invite-person-sent>
          Invited {sent}. They'll see it in Arugula when they sign in, for a week. Let them know it's there.
        </p>
      )}
      {pending.length > 0 && (
        <ul class="platform-list settings-rows" data-person-invites>
          {pending.map((i) => (
            <li key={i.id} data-person-invite={i.id}>
              <span>
                <b>{i.to_name && i.to_name !== i.to ? `${i.to_name} (${i.to})` : i.to}</b> as {ROLE_A[i.role] ?? i.role}
                {i.to_name ? "" : i.email ? ", when they sign up with that address" : ", when they sign in with that login"}
              </span>
              <span class="dim">{expiresIn(i.expires)}</span>
              <span class="settings-row-act">
                <button
                  class="secondary danger small"
                  disabled={busy}
                  data-revoke-person-invite={i.id}
                  title={`They can't join ${name} with it any more`}
                  onClick={() =>
                    void act(async () => {
                      // Already gone is gone.
                      await hubCall("DELETE", `${base}/${enc(i.id)}`).catch((e: { status?: number }) => {
                        if (e.status !== 404) throw e;
                      });
                      setReload((n) => n + 1);
                    })
                  }
                >
                  Revoke
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
      {err && <p class="control-error">{err}</p>}
    </>
  );
}

/** Labs: the flags control sets for the owner's machines (Arugula #1118),
 * as control's Teams panel lists them: yours on Personal, a team's on its
 * own, which its owners set and everyone else reads. Only for someone with
 * a machine that has Developer settings (`dev`): strangers never see Labs. */
function Labs({ owner, name }: { owner: string; name: string }) {
  const team = owner !== "personal";
  const [kept, setKept] = useState<LabsFlags | null>(null);
  const [err, setErr] = useState("");
  const [again, setAgain] = useState(0);
  useEffect(() => {
    let live = true;
    call<LabsFlags>("GET", "/api/flags").then(
      (v) => {
        if (!live) return;
        setKept(v);
        setErr("");
      },
      (e: Error) => live && setErr(e.message),
    );
    return () => void (live = false);
  }, [again]);
  const lede = team ? `Labs features turned on for ${name}'s machines.` : "Labs features turned on for every machine of yours.";
  if (!kept && err)
    return (
      <Section id="labs" title="Labs" summary="Couldn't load" lede={lede} hooks={{ "data-owner-labs": owner }}>
        <LoadFailed err={err} retry={() => setAgain((n) => n + 1)} />
      </Section>
    );
  const mine = kept?.dev ? (team ? kept.teams[owner] : { flags: kept.account, owner: true }) : undefined;
  if (!mine) return null;
  const set = async (flag: string, on: boolean | null) => {
    setErr("");
    try {
      const { flags } = await call<{ flags: Record<string, boolean> }>("POST", "/api/flags", { name: flag, on, team: team ? owner : undefined });
      setKept((k) => k && (team ? { ...k, teams: { ...k.teams, [owner]: { ...k.teams[owner], flags } } } : { ...k, account: flags }));
    } catch (e) {
      setErr((e as Error).message);
    }
  };
  const named = PUSHED.filter((f) => mine.flags[f.name] !== undefined).length;
  return (
    <Section
      id="labs"
      title="Labs"
      summary={named ? `${named} set` : "None set"}
      lede={lede}
      more={<p>A machine's own Developer settings win over these, yours over a team's.{team && !mine.owner ? ` ${name}'s owners set its own.` : ""}</p>}
      hooks={{ "data-owner-labs": owner }}
    >
      <LabsFlagList
        scope={team ? name : "your machines"}
        what={
          !team
            ? "For every machine of yours. A machine's own Developer settings win over these, and these over a team's."
            : mine.owner
              ? "For the team's machines. A machine's own Developer settings win over these, and so do its owner's settings for their machines."
              : "For the team's machines, set by its owners. A machine's own Developer settings win over these."
        }
        flags={mine.flags}
        edit={mine.owner}
        set={(flag, on) => void set(flag, on)}
        open
      />
      {err && <p class="control-error">{err}</p>}
    </Section>
  );
}

/** The default project, at the top of Project defaults: one select and a
 * Save, from the owner's settings the section already loads. */
function DefaultProject({ owner, own, projects, role, reload }: { owner: string; own: EffectiveSetting[]; projects: PlatformProject[]; role: string | undefined; reload: () => Promise<void> }) {
  const saved = ownOf(settingOf(own, "default_project"), "owner");
  const [draft, setDraft] = useState<Value>(saved);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => setDraft(saved), [owner, saved]);
  const changes = role === "owner";
  const save = async (e: Event) => {
    e.preventDefault();
    setBusy(true);
    setErr("");
    try {
      await call("PUT", `/api/owners/${enc(owner)}/settings`, { key: "default_project", value: draft });
      await reload();
    } catch (x) {
      setErr((x as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const nameOf = (id: string) => session.project(id)?.name;
  return (
    <>
      <form class="settings-row" onSubmit={save} data-default-project-form>
        <label>
          Default project{" "}
          {changes ? (
            <select class="field" value={optionOf(draft)} disabled={busy} data-default-project onChange={(e) => setDraft(e.currentTarget.value || null)}>
              <option value="">None</option>
              {choicesWith(
                projects.map((p) => p.id),
                draft,
              ).map((id) => (
                <option key={String(id)} value={String(id)}>
                  {words("default_project", id, nameOf)}
                </option>
              ))}
            </select>
          ) : (
            <b data-default-project>{words("default_project", saved, nameOf)}</b>
          )}
        </label>
        {changes && (
          <button type="submit" class="secondary small" data-default-project-save disabled={busy || draft === saved}>
            Save
          </button>
        )}
      </form>
      <p class="dim">Where its new things go when nothing says which.{changes ? "" : " Its owners choose it."}</p>
      {err && <p class="control-error">{err}</p>}
    </>
  );
}

/** Project defaults: the table, its staged changes and the bar above it. */
function ProjectDefaults({ owner, name, projects, role }: { owner: string; name: string; projects: PlatformProject[]; role: string | undefined }) {
  const [layers, setLayers] = useState<Layers | null>(null);
  const [err, setErr] = useState("");
  const [staged, setStaged] = useState<Staged>({});
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<{ write: Write; error: string }[]>([]);
  const [models, setModels] = useState<string[]>([]);
  const [spaces, setSpaces] = useState<Record<string, HostedWorkspace[]>>({});
  const [again, setAgain] = useState(0);
  const ids = projects.map((p) => p.id);
  const key = ids.join();
  const load = async () => {
    const [own, ...each] = await Promise.all([
      call<EffectiveSetting[]>("GET", `/api/owners/${enc(owner)}/settings`),
      ...ids.map((id) => call<EffectiveSetting[]>("GET", `/api/projects/${enc(id)}/settings`).catch(() => [] as EffectiveSetting[])),
    ]);
    setLayers({ owner: own, projects: Object.fromEntries(ids.map((id, i) => [id, each[i]])) });
  };
  useEffect(() => {
    let live = true;
    load().then(
      () => live && setErr(""),
      (e: Error & { status?: number }) => live && setErr(e.status === 404 ? `You're not in ${name}.` : e.message),
    );
    // The models agents may use, as a project's agent model lists them.
    if (ids[0]) call<SessionSettings>("GET", `/api/projects/${enc(ids[0])}/sessions/settings`).then((v) => live && setModels(v.models), () => {});
    // Each project's Cloud workspaces, for its agent workspace.
    void Promise.all(ids.map((id) => runs.workspaces(id))).then((ws) => live && setSpaces(Object.fromEntries(ids.map((id, i) => [id, ws[i]]))));
    return () => void (live = false);
  }, [owner, key, again]);
  const n = changes(staged);
  useHoldLeaving(n > 0);
  const writer = role !== undefined && role !== "viewer";
  const set = (scope: string, k: Key, v: Value) => layers && setStaged(stage(staged, layers, scope, k, v));
  const save = async () => {
    setBusy(true);
    const r = await send(writes(staged, owner, ids), (w) => call("PUT", w.path, w.body));
    setFailed(r.failed);
    try {
      await load();
    } catch (e) {
      setErr((e as Error).message);
    }
    setStaged(r.left);
    setBusy(false);
  };
  const cancel = () => {
    setStaged({});
    setFailed([]);
  };
  const workspaceName = (id: string) => Object.values(spaces).flat().find((w) => w.id === id)?.name;
  const projectName = (id: string) => session.project(id)?.name ?? id;
  const choices = (k: Key, project?: string): Value[] => {
    if (k === "issue_home") return ISSUE_HOMES;
    if (k === "agents_model") return models;
    if (k === "agents_workspace") return (project ? spaces[project] : [])?.map((w) => w.id) ?? [];
    if (k === "shared_characters") return project ? SHARED_CHARACTERS_PROJECT : SHARED_CHARACTERS;
    return STALL_MINUTES;
  };
  const head = owner === "personal" ? "Your default" : "Team default";
  return (
    <Section
      id="defaults"
      title="Project defaults"
      summary={layers ? defaultsSummary(layers, projects, (id) => session.project(id)?.name) : err ? "Couldn't load" : undefined}
      lede={`What ${owner === "personal" ? "your projects use" : `every project in ${name} uses`} unless it overrides it.`}
      more={<p>A highlighted cell is a project's own value. Choose Default in it to follow the default again. Changes wait for Save.</p>}
      hooks={{ "data-project-defaults": owner }}
    >
      {err && (layers ? <p class="control-error">{err}</p> : <LoadFailed err={err} retry={() => setAgain((n) => n + 1)} />)}
      {layers && (
        <>
          <DefaultProject owner={owner} own={layers.owner} projects={projects} role={role} reload={load} />
          {n > 0 && (
            <div class="defaults-bar" role="status" data-defaults-bar>
              <span data-defaults-count>{n === 1 ? "1 change" : `${n} changes`}</span>
              <button class="secondary small" disabled={busy} data-defaults-cancel onClick={cancel}>
                Cancel
              </button>
              <button class="primary small" disabled={busy} data-defaults-save onClick={() => void save()}>
                {busy ? "Saving…" : "Save"}
              </button>
            </div>
          )}
          {failed.length > 0 && (
            <div class="control-error" role="alert" data-defaults-failed>
              <p>Some changes weren't saved. They're still here to try again:</p>
              <ul>
                {failed.map((f) => (
                  <li key={`${f.write.scope}/${f.write.key}`}>
                    {f.write.scope === OWNER ? head : projectName(f.write.scope)}, {infoOf(f.write.key).name}: {f.error}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {projects.length === 0 && <p class="dim">No projects yet: the defaults count for each one it makes.</p>}
          <div class="defaults-scroll">
            <table class="settings-table defaults-table" data-defaults-table>
              <thead>
                <tr>
                  <th scope="col">Setting</th>
                  <th scope="col">{head}</th>
                  {projects.map((p) => (
                    <th scope="col" key={p.id}>
                      {p.name}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {KEYS.map((info) => {
                  const own = ownerCell(layers, staged, info.key);
                  const writes = info.owners ? role === "owner" : writer;
                  return (
                    <tr key={info.key} data-defaults-key={info.key}>
                      <th scope="row">{info.name}</th>
                      <td class={cellClass(own)} data-defaults-cell="owner">
                        {info.owner && writes ? (
                          <CellSelect
                            label={`${info.name}, ${head.toLowerCase()}`}
                            k={info.key}
                            cell={own}
                            first={`Built-in (${words(info.key, info.builtin)})`}
                            choices={choices(info.key)}
                            name={workspaceName}
                            disabled={busy}
                            set={(v) => set(OWNER, info.key, v)}
                          />
                        ) : (
                          <span class={info.owner ? undefined : "dim"} title={info.owner ? undefined : "Each project chooses its own."}>
                            {words(info.key, own.shown, workspaceName)}
                          </span>
                        )}
                      </td>
                      {projects.map((p) => {
                        const c = projectCell(layers, staged, p.id, info.key);
                        const below = defaultOf(layers, staged, info.key);
                        return (
                          <td key={p.id} class={cellClass(c)} data-defaults-cell={p.id}>
                            {writes ? (
                              <CellSelect
                                label={`${info.name}, ${p.name}`}
                                k={info.key}
                                cell={c}
                                first={`Default (${words(info.key, below, workspaceName)})`}
                                choices={choices(info.key, p.id)}
                                name={workspaceName}
                                disabled={busy}
                                set={(v) => set(p.id, info.key, v)}
                              />
                            ) : (
                              <span>{c.overridden ? words(info.key, c.shown, workspaceName) : `Default (${words(info.key, c.shown, workspaceName)})`}</span>
                            )}
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          {!writer ? (
            <p class="dim">{name}'s owners and editors change these.</p>
          ) : (
            role !== "owner" && <p class="dim">Only {name}'s owners change Allow shared characters.</p>
          )}
        </>
      )}
    </Section>
  );
}

/** What the list says of the defaults: the default project, how many are
 * set, and how many projects set their own. */
function defaultsSummary(layers: Layers, projects: PlatformProject[], nameOf: (id: string) => string | undefined): string {
  const home = `Default project: ${words("default_project", ownOf(settingOf(layers.owner, "default_project"), "owner"), nameOf)}`;
  const set = KEYS.filter((info) => ownerCell(layers, {}, info.key).overridden).length;
  const own = projects.filter((p) => KEYS.some((info) => projectCell(layers, {}, p.id, info.key).overridden)).length;
  return joined(home, set ? `${set} set here` : "Built-in defaults", own > 0 && `${plural(own, "project")} set their own`);
}

const cellClass = (c: Cell) => ["defaults-cell", c.overridden && "defaults-own", c.staged && "defaults-staged"].filter(Boolean).join(" ");

/** A cell's select: the layer below first (its own value cleared), then
 * each choice. */
function CellSelect({
  label,
  k,
  cell,
  first,
  choices,
  name,
  disabled,
  set,
}: {
  label: string;
  k: Key;
  cell: Cell;
  first: string;
  choices: Value[];
  name: (id: string) => string | undefined;
  disabled: boolean;
  set: (v: Value) => void;
}) {
  return (
    <select
      class="field"
      aria-label={label}
      title={cell.staged ? "Not saved yet" : undefined}
      value={optionOf(cell.own)}
      disabled={disabled}
      onChange={(e) => set(valueOf(k, e.currentTarget.value))}
    >
      <option value="">{first}</option>
      {choicesWith(choices, cell.own).map((v) => (
        <option key={String(v)} value={optionOf(v)}>
          {words(k, v, name)}
        </option>
      ))}
    </select>
  );
}
