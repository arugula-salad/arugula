// The overlay's other prompts: the desktop app signing in (M48), adding a
// passkey, a session shared with this account, team invites (#762,
// presigned or Ask me first)
// and an owner admitting someone who used one, and what control kept to
// say (a team joined, #103; a team deleted, #206).

import { useEffect, useState } from "preact/hooks";
import { Modal } from "../../shared/ui/modal";
import { bindAppSignIn, type AppLogin, type ControlSession, type ShareOffer, type Team } from "../control";
import type { TeamRole } from "../e2e/team.ts";
import { roleAs, roleLabel } from "../ui/roles";
import { when } from "../../shared/time";
import { describeAgent } from "../../shared/account";
import { addingPasskey } from "./adding-passkey";
import { AddedAt, clearHash, dropHash } from "./common";

/** M48: the desktop app asks to sign in as this account, or (#998) the
 * CLI's `arugula login` does. Allowing hands a grant to the app on this
 * computer (its loopback port): an app elsewhere that sent this link gets
 * nothing, so there's nothing to compare (#758). A CLI on another computer
 * takes the address the browser lands on, pasted by whoever ran it.
 * Since aru-141 (#1004) the app's window isn't made a device: it reaches
 * machines with tokens. An app from before #758 still shows a code. The
 * heading says which one asks once control says (#1018): a CLI's session
 * is its own kind, which approves nothing. The desktop app's is said as
 * what it is (Arugula #2312): whatever listens on that computer's port
 * gets what this page has, so it's a program there that says it's the
 * app. */
export function AppLoginPrompt({ s, id, app }: { s: ControlSession; id: string; app?: { id: string; nonce: string } | null }) {
  const [a, setA] = useState<AppLogin | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    s.showAppLogin(id).then(
      (a) => {
        // First run v2 (Arugula #2449): signed in already, not for this
        // ticket: sign in for it, once; then it asks as always.
        if (app && !a.auto && !a.allowed && a.kind === "app" && bindAppSignIn(app)) return;
        setA(a);
      },
      (e: Error) => setErr(e.message),
    );
  }, [id]);
  const cli = a?.kind === "cli";
  const native = a?.kind === "native";
  const desktop = a?.kind === "app";
  // First run v2's sign-in (Arugula #2449): control says this session
  // signed in with GitHub for this ticket, from the nonce only the app
  // that asked holds, past GitHub's account picker. Then that was the yes.
  // Anywhere else, or from a control before, it asks.
  const own = a?.kind === "app" && !a.allowed && a.auto === true;
  useEffect(() => {
    if (!own) return;
    s.allowAppLogin(id, "app").then(
      (to) => void (location.href = to),
      (e: Error) => setErr(e.message),
    );
  }, [own]);
  if (own && !err)
    return (
      <Modal close={clearHash}>
        <p class="dim" data-app-login-own>
          Signing the app in…
        </p>
      </Modal>
    );
  return (
    <Modal close={clearHash}>
      <h2 data-app-login-kind={a?.kind ?? ""}>{cli ? "Sign in the CLI?" : desktop ? "Sign in a program on this computer?" : "Sign in the app?"}</h2>
      {err ? <p class="control-error" data-app-login-error>{err}</p> : null}
      {a?.allowed ? (
        <p data-app-login-error>This sign-in was already allowed. Start it again in the {cli ? "terminal" : "app or CLI"} if it didn't finish.</p>
      ) : a ? (
        <>
          <p>
            <b data-app-login-name>{a.name}</b> asks to sign in as you{cli ? ", as the Arugula command line" : ""}.
            {a.code ? (
              <>
                {" "}
                Check the app shows <b data-app-login-code={a.code}>{a.code}</b>.
              </>
            ) : null}
          </p>
          {a.same_network ? null : (
            <p class="control-error" data-app-login-elsewhere>
              It asked from another network ({a.from}) than this browser's. If you didn't start it yourself, on a computer of yours, cancel.
            </p>
          )}
          {desktop ? (
            <p data-app-login-app>
              It's a program on this computer that says it's the Arugula app, and it gets what this page has: your machines, chat and projects,
              adding machines and allowing other sign-ins. Anything running as you on this computer could ask, so allow it only if you just pressed
              Sign in in the Arugula app.
            </p>
          ) : null}
          {native ? (
            <p data-app-login-native>
              It reaches your machines, chat and projects, as this page does. It can't approve sign-ins or deploys, or add passkeys: do those
              in a browser.
            </p>
          ) : null}
          {cli ? (
            <p data-app-login-cli>
              It reaches your machines and does what the command line does. It can't approve sign-ins or deploys, add passkeys or change a
              team's members: agents on that computer can read its sign-in.
            </p>
          ) : null}
          <p class="dim">
            Only the app or CLI that asked can finish it. If you didn't just press Sign in in the Arugula app, or run <code>arugula login</code>,
            cancel: someone may have sent you this link.
          </p>
          <div class="prompt-buttons">
            <button class="secondary" onClick={clearHash}>Cancel</button>
            <button
              class="primary"
              data-app-login-allow
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  // To the app's loopback port, which sends this page back;
                  // or a native app's callback, which closes its sheet.
                  location.href = await s.allowAppLogin(id, a.kind);
                } catch (e) {
                  setErr((e as Error).message);
                  setBusy(false);
                }
              }}
            >
              Allow
            </button>
          </div>
        </>
      ) : err ? null : (
        <p class="dim">Looking it up…</p>
      )}
    </Modal>
  );
}

/** A passkey made for an account that has some: one of them agrees before
 * control keeps it, so a session alone can't add one. Its own click, as a
 * browser asks for a passkey only on one. */
export function ConfirmPasskey({ s }: { s: ControlSession }) {
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  // What's being added (#471): a passkey's confirmation is all it takes.
  const p = s.passkeyToConfirm;
  return (
    <Modal close={() => s.dropPasskey()}>
      <h2>Confirm the new passkey</h2>
      <p data-passkey-confirm>
        Your new passkey is made. Confirm it with a passkey you already have: nobody adds one to your account without one of yours. Every device
        of yours hears that it was added.
      </p>
      {p ? (
        <p data-passkey-adding={p.provider ?? ""} title={when(p.made)}>
          {addingPasskey(p.provider, describeAgent(navigator.userAgent), p.made)}
        </p>
      ) : null}
      {err ? <p class="control-error">{err}</p> : null}
      <div class="prompt-buttons">
        <button class="secondary" onClick={() => s.dropPasskey()}>Cancel</button>
        <button
          class="primary"
          data-passkey-confirm-go
          disabled={busy}
          onClick={() => {
            setBusy(true);
            s.confirmPasskey().catch((e: Error) => {
              setErr(e.name === "NotAllowedError" ? "Cancelled." : e.message);
              setBusy(false);
            });
          }}
        >
          Confirm with a passkey
        </button>
      </div>
    </Modal>
  );
}

/** Back from signing in with GitHub again to add a passkey (an account
 * with none needs a sign-in from the last few minutes): make it now. */
export function AddPasskeyAgain({ s }: { s: ControlSession }) {
  const [err, setErr] = useState("");
  return (
    <Modal close={clearHash}>
      <h2>Add a passkey</h2>
      <p data-add-passkey-again>You signed in with GitHub again. Add the passkey now: it signs you in without GitHub from then on.</p>
      {err ? <p class="control-error">{err}</p> : null}
      <div class="prompt-buttons">
        <button class="secondary" onClick={clearHash}>Not now</button>
        <button
          class="primary"
          data-add-passkey
          onClick={() =>
            s.addPasskey().then(clearHash, (e: Error) => setErr(e.name === "NotAllowedError" ? "Cancelled." : e.message))
          }
        >
          Add a passkey
        </button>
      </div>
    </Modal>
  );
}

/** Back from handing the app its grant. */
export function AppLoginDone() {
  useEffect(() => {
    const t = setTimeout(clearHash, 6000);
    return () => clearTimeout(t);
  }, []);
  return (
    <Modal close={clearHash}>
      <h2>Sign in the app?</h2>
      <p data-app-login-done>
        Signed in: the app's window reaches your machines as you. Its own machine joins separately, with a code, and doesn't need this.
      </p>
      <div class="prompt-buttons">
        <button class="primary" onClick={clearHash}>
          Done
        </button>
      </div>
    </Modal>
  );
}

/** Someone shares a session on their machine with this account: it's
 * listed (and its notifications reach here) only once accepted. */
export function ShareOfferPrompt({ s, o }: { s: ControlSession; o: ShareOffer }) {
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const who = o.owner_name || o.owner_login || "Someone";
  const answer = (accept: boolean) => async () => {
    setBusy(true);
    try {
      await s.answerShare(o.daemon, accept);
    } catch (e) {
      setErr((e as Error).message);
    }
    setBusy(false);
  };
  return (
    <Modal>
      <h2>A shared session</h2>
      <p data-share-offer={o.daemon}>
        <b data-share-offer-owner>{who}</b>
        {o.owner_login && o.owner_login !== who ? ` (${o.owner_login})` : ""} wants to share a session on their machine{" "}
        <b data-share-offer-machine>{o.name}</b> with you.
      </p>
      <p class="dim">Accept only if you know them. Accepting lists the machine here and lets its notifications reach you.</p>
      {err ? <p class="control-error">{err}</p> : null}
      <div class="prompt-buttons">
        <button class="secondary" data-share-decline disabled={busy} onClick={answer(false)}>
          Decline
        </button>
        <button class="primary" data-share-accept disabled={busy} onClick={answer(true)}>
          Accept
        </button>
      </div>
    </Modal>
  );
}

/** An owner said yes to this account's request (#103). */
export function Joined({ s }: { s: ControlSession }) {
  const j = s.joined!;
  const has = s.daemons.some((d) => d.team === j.team);
  return (
    <Modal close={() => s.sawJoined()}>
      <h2 data-joined={j.team}>You're in {j.name}</h2>
      <p>{has ? "Its machines are in your host list now." : "Its machines appear here when an owner adds one."}</p>
      <div class="prompt-buttons">
        <button class="primary" onClick={() => s.sawJoined()}>
          OK
        </button>
      </div>
    </Modal>
  );
}

/** Something control kept to tell this account (#206: a team it was in
 * was deleted while this page wasn't open, or was). */
export function Notice({ s, n }: { s: ControlSession; n: ControlSession["notices"][number] }) {
  return (
    <Modal close={() => void s.sawNotice(n.id)}>
      <h2 data-notice={n.id}>{n.title}</h2>
      <p>{n.body}</p>
      <div class="prompt-buttons">
        <button class="primary" onClick={() => void s.sawNotice(n.id)}>
          OK
        </button>
      </div>
    </Modal>
  );
}

/** An Ask me first link: `code` is its one-time key's seed (#762), or,
 * for a link from before (`old`), a code that no longer works. A link that
 * can't be used (old, expired, never was) says so plainly with Close: it
 * isn't the person's mistake. */
export function InvitePrompt({ s, team, code, old }: { s: ControlSession; team: string; code: string; old: boolean }) {
  const [info, setInfo] = useState<{ name: string; role: TeamRole } | null>(null);
  const [gone, setGone] = useState("");
  const [err, setErr] = useState("");
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (old) return setGone("This invite link is from an older version of Arugula. Ask for a new one.");
    s.showInvite(team, code).then(setInfo, (e: Error) => setGone(e.message));
  }, [team, code, old]);
  return (
    <Modal close={clearHash}>
      <h2>Join a team?</h2>
      {gone ? <p data-invite-gone>{gone}</p> : null}
      {err ? <p class="control-error">{err}</p> : null}
      {info && !done ? (
        <p>
          You're invited to <b data-invite-team={team}>{info.name}</b> {roleAs(info.role)}.
        </p>
      ) : null}
      {done ? <p data-invite-pending>Asked to join. An owner adds you when they're next here; their machines appear once they do.</p> : null}
      <div class="prompt-buttons">
        <button class="secondary" onClick={clearHash}>{gone ? "Close" : done ? "Done" : "Not now"}</button>
        {!done && !gone ? (
          <button
            class="primary"
            data-accept-invite
            disabled={!info}
            onClick={() =>
              s.acceptInvite(team, code).then(
                () => {
                  dropHash();
                  setDone(true);
                },
                (e: Error) => setErr(e.message),
              )
            }
          >
            Join
          </button>
        ) : null}
      </div>
    </Modal>
  );
}

/** A presigned invite: accepting it is the whole of joining. */
export function PresignedPrompt({ s, team, seed }: { s: ControlSession; team: string; seed: string }) {
  const [info, setInfo] = useState<{ name: string; role: TeamRole } | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  // In it, whether by this click or before (the page may redraw this
  // prompt as the team's machines arrive).
  const member = s.teams.find((t) => t.team === team && t.role);
  useEffect(() => {
    if (member) return dropHash();
    s.showPresigned(team, seed).then(
      (p) => setInfo({ name: p.name, role: p.invite.role }),
      (e: Error) => setErr(e.message),
    );
  }, [team, seed]);
  const join = () => {
    setBusy(true);
    s.redeem(team, seed)
      .then(dropHash)
      .catch((e: Error) => setErr(e.message))
      .finally(() => setBusy(false));
  };
  return (
    <Modal close={clearHash}>
      <h2>{member ? `You're in ${member.roster.name}` : `Join ${info?.name ?? "a team"}?`}</h2>
      {err ? <p class="control-error">{err}</p> : null}
      {member ? (
        <p data-invite-joined>Its machines appear in the host menu.</p>
      ) : info ? (
        <p>
          You're invited to <b data-invite-team={team}>{info.name}</b> {roleAs(info.role)}. Joining adds you right away; its owners are told.
        </p>
      ) : null}
      <div class="prompt-buttons">
        <button class="secondary" onClick={clearHash}>{member ? "Done" : "Not now"}</button>
        {!member ? (
          <button class="primary" data-accept-invite disabled={!info || busy} onClick={join}>
            {busy ? "Joining…" : `Join ${info?.name ?? ""}`.trim()}
          </button>
        ) : null}
      </div>
    </Modal>
  );
}

/** Someone used an Ask me first link (#762). The link's one-time key
 * vouched for their account (`askOk`), so there's nothing to compare:
 * the owner only decides. Not now turns the request down; the link still
 * works if they ask again. */
export function AdmitPrompt({ s, team, req }: { s: ControlSession; team: Team; req: Team["requests"][number] }) {
  const [err, setErr] = useState("");
  return (
    <Modal>
      <h2>Add to {team.roster.name}?</h2>
      <p data-admit={req.account}>
        <b>{req.name}</b> used an owner's invite link (made <AddedAt at={req.invite.made} />, for {roleFor(req.invite.role)}).
      </p>
      {err ? <p class="control-error">{err}</p> : null}
      <div class="prompt-buttons">
        <button class="secondary" data-admit-no onClick={() => s.rejectRequest(team.team, req.account).catch((e: Error) => setErr(e.message))}>
          Not now
        </button>
        <button class="primary" data-admit-yes onClick={() => s.admit(team.team, req).catch((e: Error) => setErr(e.message))}>
          Add them
        </button>
      </div>
    </Modal>
  );
}

/** "an owner", "someone who drives". */
const roleFor = (role: TeamRole) => (role === "owner" ? "an owner" : `someone who ${roleLabel(role)}`);
