// Adding a machine (#98): the no-machines screen with the account's menu
// (#97) and any team it's waiting on (#103), the install and join steps, a
// team's join command (#332), and looking up a join code.

import { useState } from "preact/hooks";
import { chat } from "../../shared/chat-store";
import { openPlatform, platformHref, platformOrigin } from "../platform-links";
import { CopyText } from "../../shared/ui/copy";
import { useSubscribe } from "../../shared/ui/hooks";
import { MenuLayer } from "../../shared/ui/menu";
import { JOIN_HASH, type ControlSession, type Team } from "../control";
import { splitJoinCode } from "../e2e/cert.ts";
import { AccountButton } from "../ui/app-bar";
import { MovingNote } from "../ui/moving-note";
import { DeploysWaitingNote } from "../ui/deploys-waiting";
import { movesInto } from "../../shared/team-adds.ts";
import { Mark } from "../../shared/ui/icons";

/** Ready, but no machine to show yet: the account's menu (#97), any team
 * this account is waiting on (#103), and how to add a machine (#98). */
export function NoMachines({ s }: { s: ControlSession }) {
  useSubscribe((fn) => chat.subscribe(fn));
  useSubscribe((fn) => {
    addEventListener("hashchange", fn);
    return () => removeEventListener("hashchange", fn);
  });
  // Arugula #2160: a machine's join is on the page (its dialog, or added
  // without one): no steps to add one, and no word of teams behind it.
  const joining = JOIN_HASH.test(location.hash);
  return (
    <div class="control-page">
      <header class="control-account" data-account-bar>
        {/* The mark, as the app's bar has it (UI audit #179). */}
        <span class="control-who control-brand">
          <Mark />
          Arugula
        </span>
        <AccountButton client={null} />
      </header>
      <MenuLayer />
      <MovingNote />
      {/* #468: a deploy waiting for you, with no machine needed. */}
      <DeploysWaitingNote />
      <main>
        {s.asked.map((a) => (
          <p key={a.team} class="control-asked" data-asked={a.team}>
            Waiting for {a.owners.length ? a.owners.join(" or ") : "an owner"} to add you to <b>{a.name}</b>. Their machines appear here when they do.
          </p>
        ))}
        {/* M123: chat is control's, and needs no machine; it's on the
            platform page (M153), when there's one. */}
        {platformOrigin() && chat.on && (
          <button class="secondary" data-open-chat onClick={() => openPlatform("/chat")}>
            Chat
          </button>
        )}
        {joining ? null : (
          <>
            <h1>{s.asked.length ? "Add your own machine" : "Add a machine"}</h1>
            <InTheCloud />
            <AddMachine s={s} />
          </>
        )}
      </main>
    </div>
  );
}

/** The other way to add one (Arugula #2200): a machine in the cloud,
 * with nothing to install, made on the platform page's Add a machine,
 * which says whether this account may. Nothing without a platform page. */
function InTheCloud() {
  const to = "/machines?add&cloud";
  const href = platformHref(to);
  if (!href) return null;
  return (
    <p class="control-explain" data-no-machines-cloud>
      Can't install anything here?{" "}
      <a
        href={href}
        onClick={(e) => {
          e.preventDefault();
          openPlatform(to);
        }}
      >
        Add a machine in the cloud
      </a>
      : nothing to install.
    </p>
  );
}

/** For an account in no team (#1825): a machine someone added to their
 * team is the team's, and `arugulad join` on it says it's in already, but
 * that never puts the account running it in the team. Only an owner's
 * invite does. Said where it bites, under the join command and in Teams,
 * never as the first thing a new account reads (Arugula #2335): being in
 * no team is fine. */
export function NotInATeam({ s }: { s: ControlSession }) {
  if (!s.teamsLoaded || s.teams.length) return null;
  return (
    <p class="dim control-explain" data-not-in-team>
      Already in someone's team? If <code>arugulad join</code> says the machine is in one, that team has it, not your account: ask one of its owners for an invite link, and open it here. Its machines show up once you're in.
    </p>
  );
}

// The site's download links (#2280): on a desktop, people install from a
// download, never a pasted `curl | sh` or `irm | iex` (aru-147).
const RELEASE = "https://github.com/arugula-salad/arugula/releases/download/app-latest";
const DOWNLOAD_MAC = `${RELEASE}/arugula-desktop-macos-arm64.dmg`;
const DOWNLOAD_WINDOWS = `${RELEASE}/arugula-desktop-windows-x86_64-setup.exe`;
const DOWNLOADS = "https://github.com/arugula-salad/arugula/releases/tag/app-latest";
/** A machine with no screen has no download button: what it runs instead. */
const SERVER_INSTALL = "curl -fsSL https://arugula.io/install.sh | sh";

export function AddMachine({ s }: { s: ControlSession }) {
  return (
    <div class="control-add">
      <ol class="control-steps">
        <li>
          <b>Install Arugula on the machine.</b> Download the app:
          <div class="k-row-actions">
            <a class="k-button is-primary" href={DOWNLOAD_MAC} data-download-mac>
              Download for macOS
            </a>
            <a class="k-button is-primary" href={DOWNLOAD_WINDOWS} data-download-windows>
              Download for Windows
            </a>
          </div>
          <span class="dim">
            That's an Apple silicon Mac; an Intel Mac and Linux are in <a href={DOWNLOADS} target="_blank" rel="noopener">the other downloads</a>. Or with{" "}
            <a href="https://docs.arugula.io/install/#homebrew-macos-linux" target="_blank" rel="noopener" data-install-homebrew>
              Homebrew
            </a>
            .
          </span>
          On a server, or a machine without a screen:
          <CopyText text={SERVER_INSTALL} data-install-server />
        </li>
        <li>
          <b>Join it to this account:</b>
          <CopyText text={`~/.local/bin/arugulad join ${s.info.url}`} data-join-cmd />
          On Windows, in a new PowerShell window:
          <CopyText text={`arugulad join ${s.info.url}`} data-join-cmd-windows />
          {s.teams
            .filter(movesInto)
            .map((t) => (
              <TeamJoin key={t.team} s={s} t={t} />
            ))}
          <NotInATeam s={s} />
        </li>
        <li>
          <b>Add it here.</b> It prints a link and a code: open the link here, or type the code below. Codes last 15 minutes.
          <JoinCodeForm s={s} />
        </li>
      </ol>
      <p class="dim">
        A <i>machine</i> runs your terminals; any browser or phone you sign in on reaches them.
      </p>
    </div>
  );
}

/** How a machine joins a team (#332: its owners and editors add their own, #1184), in the
 * same words on Add a machine and in Teams. */
export function TeamJoin({ s, t, here }: { s: ControlSession; t: Team; here?: boolean }) {
  return (
    <>
      <span class="dim">
        To add a machine to <b>{t.roster.name}</b>, run this on it, or move one you have with <i>Team …</i> in <i>Machines</i>:
      </span>
      <CopyText text={`arugulad join ${s.info.url} --team ${t.team}`} {...(here ? { "data-team-join": true } : { "data-team-join-step": t.team })} />
    </>
  );
}

function JoinCodeForm({ s }: { s: ControlSession }) {
  const [code, setCode] = useState("");
  return (
    <form
      class="control-code"
      onSubmit={(e) => {
        e.preventDefault();
        // The whole code, secret too (#760): it stays in this page.
        const j = splitJoinCode(code.trim());
        location.hash = `join=${j ? (j.secret ? `${j.code}.${j.secret}` : j.code) : code.trim()}`;
      }}
    >
      <input class="control-join-code" placeholder="XXXXX-XXXXX.XXXX-XXXX-XXXX-XXXX" value={code} onInput={(e) => setCode((e.target as HTMLInputElement).value)} aria-label="Join code" />
      <button type="submit" class="primary" disabled={!code.trim() || s.phase !== "ready"}>
        Add…
      </button>
    </form>
  );
}
