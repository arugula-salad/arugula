// The screenshots' demo (`just screenshots`, `just recording`): a
// throwaway daemon with a demo HOME (a prompt, a small repo, a stand-in
// `cargo`) and a scripted agent, and the helpers the specs drive the app
// with. Nothing here is real.

import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";
import type { PaneId } from "../src/shared/proto";
import { inProject, open, paneEl, panes, ready, text } from "../e2e/helpers";
import { fixturePage } from "../e2e/fixture-page";
import { HERE, MINE, P, PERSONAL } from "./team";

const agent = join(dirname(fileURLToPath(import.meta.url)), "demo_acp.py");

/** The pinned code-server, if this machine has it already. */
export const codeServer = (() => {
  const dir = join(process.env.HOME ?? "", ".cache/arugula/code-server");
  if (!existsSync(dir)) return null;
  const bin = readdirSync(dir).map((v) => join(dir, v, "bin/code-server")).find(existsSync);
  return bin ?? null;
})();

export const SESSION_RS = `use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::token::{Token, TokenError};

/// Sessions by id, each with an expiry. Expired sessions are swept
/// lazily, on the next read, and by \`sweep\` on a timer.
pub struct Store {
    sessions: HashMap<SessionId, Session>,
    ttl: Duration,
    clock: Box<dyn Clock>,
}

impl Store {
    pub fn new(ttl: Duration, clock: impl Clock + 'static) -> Self {
        Self { sessions: HashMap::new(), ttl, clock: Box::new(clock) }
    }

    pub fn create(&mut self, user: UserId) -> (SessionId, Token) {
        let id = SessionId::random();
        let expires = self.clock.now() + self.ttl;
        self.sessions.insert(id, Session { user, expires });
        (id, Token::sign(id, expires))
    }

    pub fn get(&mut self, id: &SessionId) -> Option<&Session> {
        let now = self.clock.now();
        if self.sessions.get(id).is_some_and(|s| s.expires <= now) {
            self.sessions.remove(id);
        }
        self.sessions.get(id)
    }

    pub fn refresh(&mut self, id: &SessionId) -> Result<Token, TokenError> {
        let now = self.clock.now();
        let s = self.sessions.get_mut(id).ok_or(TokenError::Unknown)?;
        s.expires = now + self.ttl;
        Ok(Token::sign(*id, s.expires))
    }
}
`;

const BASHRC = `PS1='\\[\\e]0;\\w\\a\\]\\[\\e[1;32m\\]priya@priya-mbp\\[\\e[0m\\]:\\[\\e[1;34m\\]\\w\\[\\e[0m\\]\\$ '
alias ls='ls --color=auto'
export EDITOR=nvim LESS=-R GIT_PAGER=cat
`;

// A stand-in for cargo: the first test run fails, the rest pass.
const CARGO = `#!/bin/sh
f="$HOME/.cache/demo-cargo-runs"; n=$(cat "$f" 2>/dev/null || echo 0); echo $((n + 1)) > "$f"
g() { printf '\\033[1;32m%12s\\033[0m %s\\n' "$1" "$2"; }
g Compiling "game-night v0.4.2 (/home/priya/src/game-night)"
sleep 0.4
g Finished "\\\`test\\\` profile [unoptimized + debuginfo] target(s) in 2.31s"
g Running "unittests src/lib.rs"
echo; echo "running 6 tests"
for t in creates_a_session refreshes_before_expiry rejects_a_forged_token expires_after_ttl revokes_on_logout survives_a_restart; do
  if [ "$n" = 0 ] && [ $t = expires_after_ttl ]; then r='\\033[31mFAILED\\033[0m'; else r='\\033[32mok\\033[0m'; fi
  printf "test session::tests::%s ... $r\\n" $t
done
echo
if [ "$n" = 0 ]; then
  echo "---- session::tests::expires_after_ttl stdout ----"
  echo "thread 'session::tests::expires_after_ttl' panicked at src/session.rs:212:9:"
  echo "assertion failed: store.get(&id).is_none()"
  echo; printf 'test result: \\033[31mFAILED\\033[0m. 5 passed; 1 failed; 0 ignored; finished in 0.14s\\n'
  exit 101
fi
printf 'test result: \\033[32mok\\033[0m. 6 passed; 0 failed; 0 ignored; finished in 0.02s\\n'
`;

// A stand-in for npm: `npm run dev` says what Vite would, then serves web/.
const NPM = (DEV_PORT: number) => `#!/bin/sh
printf '\\n> game-night-web@0.4.2 dev\\n> vite\\n\\n'
sleep 0.3
printf '  \\033[1;32mVITE\\033[0m \\033[32mv6.3.5\\033[0m  ready in \\033[1m284\\033[0m ms\\n\\n'
printf '  \\033[32m➜\\033[0m  \\033[1mLocal\\033[0m:   \\033[36mhttp://localhost:\\033[1m${DEV_PORT}\\033[0;36m/\\033[0m\\n'
printf '  \\033[2m➜  Network: use --host to expose\\033[0m\\n'
printf '  \\033[2m➜  press h + enter to show help\\033[0m\\n'
exec python3 -m http.server ${DEV_PORT} --bind 127.0.0.1 --directory web >/dev/null 2>&1
`;

// What the dev server serves: the Game night app itself.
const ADMIN_HTML = `<!doctype html>
<html><head><meta charset="utf-8"><title>Game night</title>
<style>
body { margin: 0; font: 15px/1.5 system-ui, sans-serif; background: #fbf7f0; color: #2a2118; }
header { display: flex; align-items: center; gap: 12px; padding: 16px 28px; background: #fff; border-bottom: 1px solid #eadfcd; }
header b { font-size: 18px; }
header span { margin-left: auto; color: #8a7a64; font-size: 13px; }
main { display: grid; grid-template-columns: 1.4fr 1fr; gap: 20px; padding: 24px 28px; }
.card { background: #fff; border: 1px solid #eadfcd; border-radius: 12px; padding: 16px 18px; }
h2 { margin: 0 0 4px; font-size: 22px; } h3 { margin: 0 0 10px; font-size: 13px; text-transform: uppercase; letter-spacing: .05em; color: #8a7a64; }
.when { color: #8a7a64; margin-bottom: 14px; }
.game { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid #f2eadc; }
.game i { width: 38px; height: 38px; border-radius: 8px; display: grid; place-items: center; font-style: normal; font-size: 20px; background: #f6efe2; }
.game small { color: #8a7a64; display: block; }
.votes { margin-left: auto; font-weight: 600; color: #b5532c; }
.who { display: flex; align-items: center; gap: 10px; padding: 7px 0; }
.who b { width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; color: #fff; font-size: 12px; }
.yes { margin-left: auto; color: #2f7d4a; font-size: 13px; } .maybe { margin-left: auto; color: #b07a12; font-size: 13px; }
button { margin-top: 14px; width: 100%; padding: 10px; border: 0; border-radius: 8px; background: #b5532c; color: #fff; font: inherit; font-weight: 600; }
</style></head><body>
<header><b>🎲 Game night</b><span>v0.4.2 · dev</span></header>
<main>
<div class="card">
<h2>Thursday, 7pm</h2><div class="when">At Priya's · 6 coming · vote for what we play</div>
<div class="game"><i>🚂</i><div>Ticket to Ride<small>2–5 players · 60 min</small></div><span class="votes">5 votes</span></div>
<div class="game"><i>🐦</i><div>Wingspan<small>1–5 players · 70 min</small></div><span class="votes">4 votes</span></div>
<div class="game"><i>🕵️</i><div>Codenames<small>4–8 players · 15 min</small></div><span class="votes">3 votes</span></div>
<div class="game"><i>🏝️</i><div>Catan<small>3–4 players · 90 min</small></div><span class="votes">1 vote</span></div>
</div>
<div class="card">
<h3>Who's coming</h3>
<div class="who"><b style="background:#b5532c">PR</b>Priya<span class="yes">hosting</span></div>
<div class="who"><b style="background:#2f7d4a">MK</b>Marcus<span class="yes">yes</span></div>
<div class="who"><b style="background:#4061a8">JL</b>Jen<span class="yes">yes</span></div>
<div class="who"><b style="background:#8a4fb0">TO</b>Tomás<span class="yes">yes, bringing snacks</span></div>
<div class="who"><b style="background:#b07a12">SA</b>Sam<span class="yes">yes</span></div>
<div class="who"><b style="background:#6b7088">DE</b>Dev<span class="maybe">maybe</span></div>
<button>I'm in</button>
</div>
</main></body></html>
`;

// The fix an agent made, for the changes shot: a Clock, and the sweep.
export const CLOCK_RS = `use std::time::Instant;

/// Where the session store reads the time, so tests can move it.
pub trait Clock: Send {
    fn now(&self) -> Instant;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
`;

export const SWEEP = `
    /// Drop every expired session; how many went.
    pub fn sweep(&mut self) -> usize {
        let now = self.clock.now();
        let before = self.sessions.len();
        self.sessions.retain(|_, s| s.expires > now);
        before - self.sessions.len()
    }
}
`;

function git(home: string, cwd: string, ...args: string[]) {
  execFileSync("git", args, {
    cwd,
    env: {
      ...process.env,
      GIT_AUTHOR_NAME: "Priya",
      GIT_AUTHOR_EMAIL: "priya@example.com",
      GIT_COMMITTER_NAME: "Priya",
      GIT_COMMITTER_EMAIL: "priya@example.com",
      GIT_AUTHOR_DATE: "2026-09-28T10:00:00Z",
      GIT_COMMITTER_DATE: "2026-09-28T10:00:00Z",
      HOME: home,
    },
  });
}

/** The demo HOME under `root`: a prompt, a small repo, stand-ins for
 * `cargo` and `npm`, and the scripted agent. */
function demoHome(root: string, devPort: number): string {
  const home = join(root, "demo");
  const repo = join(home, "src/game-night");
  mkdirSync(join(repo, "src"), { recursive: true });
  mkdirSync(join(home, "bin"));
  mkdirSync(join(home, ".cache"));
  writeFileSync(join(home, ".bashrc"), BASHRC);
  writeFileSync(join(home, "bin/cargo"), CARGO);
  chmodSync(join(home, "bin/cargo"), 0o755);
  // The scripted agent, under a name that says what it is, and under
  // Claude Code's, for the recording: the app names a block by its command.
  for (const name of ["demo-agent", "claude-code"]) {
    writeFileSync(join(home, "bin", name), `#!/bin/sh\nexec python3 ${agent}\n`);
    chmodSync(join(home, "bin", name), 0o755);
  }
  writeFileSync(join(repo, "Cargo.toml"), '[package]\nname = "game-night"\nversion = "0.4.2"\nedition = "2024"\n');
  git(home, repo, "init", "-q", "-b", "main");
  const commits: [string, string, string][] = [
    ["src/lib.rs", "pub mod session;\npub mod token;\n", "Start the game night server"],
    ["src/token.rs", "// Signed session tokens.\n", "Signed tokens with an expiry"],
    ["src/session.rs", SESSION_RS.replace(/clock\.now\(\)/g, "Instant::now()"), "A session store with a TTL"],
    ["README.md", "# Game night\n", "Document the session lifecycle"],
    ["src/session.rs", SESSION_RS, "Sessions read the time from a Clock"],
  ];
  for (const [file, body, msg] of commits) {
    writeFileSync(join(repo, file), body);
    git(home, repo, "add", "-A");
    git(home, repo, "commit", "-q", "-m", msg);
  }
  writeFileSync(join(home, "bin/npm"), NPM(devPort));
  chmodSync(join(home, "bin/npm"), 0o755);
  // The admin page, out of git's way (the shots show `git status`).
  mkdirSync(join(repo, "web"));
  writeFileSync(join(repo, "web/index.html"), ADMIN_HTML);
  writeFileSync(join(repo, ".git/info/exclude"), "web/\n");
  git(home, repo, "checkout", "-q", "-b", "fix-flaky-expiry");
  writeFileSync(join(repo, "src/session.rs"), SESSION_RS + "\n// TODO: sweep on a timer\n");
  return home;
}

/** The demo: its HOME and its daemon on `port` (and its block port, the
 * next one up), under a temporary root. `env` goes to the daemon and the
 * agents it starts. */
export class Demo {
  readonly root: string;
  readonly home: string;
  readonly state: string;
  readonly base: string;
  daemon: ChildProcess | undefined;

  constructor(
    readonly port: number,
    devPort: number,
    private env: Record<string, string> = {},
  ) {
    // Real (macOS's /var is /private/var), so the prompt says ~.
    this.root = realpathSync(mkdtempSync(join(tmpdir(), "arugula-shots-")));
    this.state = join(this.root, "state");
    mkdirSync(this.state);
    this.home = demoHome(this.root, devPort);
    this.base = `http://127.0.0.1:${port}`;
  }

  get repo() {
    return join(this.home, "src/game-night");
  }

  async start() {
    const nvim = ["/usr/bin", "/opt/homebrew/bin", "/usr/local/bin", `${process.env.HOME}/.local/bin`].find((d) => existsSync(join(d, "nvim")));
    this.daemon = spawn(
      "../target/debug/arugulad",
      [
        ...["--listen", `127.0.0.1:${this.port}`, "--state-dir", this.state],
        ...["--shell", "bash", "--no-manager-env", "--tailscale-socket", "/nonexistent/tailscaled.sock"],
        ...["--block-listen", `127.0.0.1:${this.port + 1}`],
        // Not this computer's own name.
        ...["--name", "priya-mbp"],
        // The pinned code-server, if this machine has it already, rather
        // than a download into the demo HOME.
        ...(codeServer ? ["--code-server", codeServer] : []),
      ],
      {
        stdio: "ignore",
        env: {
          HOME: this.home,
          SHELL: "/bin/bash",
          USER: "priya",
          LANG: "C.UTF-8",
          TERM: "xterm-256color",
          // macOS's bash says to use zsh otherwise, in every shot.
          BASH_SILENCE_DEPRECATION_WARNING: "1",
          // No "a newer release is out" chip in the pictures.
          ARUGULA_NO_UPDATE_CHECK: "true",
          // The browser's cookie and Node's fetch carry this (e2e/local-token.ts).
          ARUGULA_LOCAL_TOKEN_FILE: process.env.ARUGULA_LOCAL_TOKEN_FILE!,
          ...this.env,
          PATH: [join(this.home, "bin"), nvim, "/usr/local/bin", "/usr/bin", "/bin"].filter(Boolean).join(":"),
        },
      },
    );
    for (let i = 0; i < 100; i++) {
      try {
        if ((await fetch(`${this.base}/api/host`)).ok) return;
      } catch {
        // not up yet
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    throw new Error("daemon did not start");
  }

  /** Kill the daemon and start it again on the same state. */
  async restart() {
    this.daemon?.kill("SIGKILL");
    await new Promise((r) => this.daemon!.once("exit", r));
    await this.start();
  }

  stop() {
    this.daemon?.kill("SIGKILL");
    // And its panes' shims, which outlive it on purpose (their state is under root).
    try {
      execFileSync("pkill", ["-KILL", "-f", this.root]);
    } catch {
      // none left
    }
    rmSync(this.root, { recursive: true, force: true, maxRetries: 5 });
  }
}

export const intent = (page: Page, i: object) => page.evaluate((i) => window.__arugula.client.intent(i as never), i);

/** Split a pane and return the new one. */
export async function split(page: Page, pane: PaneId, edge: "right" | "bottom"): Promise<PaneId> {
  const before = await panes(page);
  await intent(page, { op: "split", pane, edge });
  await expect.poll(async () => (await panes(page)).length).toBe(before.length + 1);
  const id = (await panes(page)).find((p) => !before.includes(p))!;
  await ready(page, id);
  return id;
}

/** Type a line into a pane's shell. */
export async function line(page: Page, pane: PaneId, s: string) {
  await paneEl(page, pane).click({ position: { x: 60, y: 60 } });
  await page.keyboard.type(`${s}\n`, { delay: 4 });
}

export async function prompted(page: Page, pane: PaneId, n: number) {
  await expect.poll(async () => ((await text(page, pane)).match(/priya@priya-mbp/g) ?? []).length).toBeGreaterThanOrEqual(n);
}

export const session = (page: Page) => page.evaluate(() => window.__arugula.client.session!);
export const tabId = (page: Page) => page.evaluate(() => window.__arugula.client.tabView()!.id);

export const tabIds = (page: Page) =>
  page.evaluate(() => {
    const c = window.__arugula.client;
    return c.state!.sessions.find((s) => s.id === c.session)!.tabs as number[];
  });

/** A new tab, named, shown; returns its id. */
export async function newTab(page: Page, name: string): Promise<number> {
  const before = await tabIds(page);
  await intent(page, { op: "new_tab", session: await session(page), from_pane: null });
  await expect.poll(async () => (await tabIds(page)).length).toBe(before.length + 1);
  const id = (await tabIds(page)).find((t) => !before.includes(t))!;
  await intent(page, { op: "rename_tab", tab: id, name });
  await expect.poll(() => tabId(page)).toBe(id);
  return id;
}

/** A new session, named, shown (one per picture after the first: the
 * Machines page draws a session as a card); returns its id. */
export async function newSession(page: Page, name: string): Promise<number> {
  const before = await page.evaluate(() => window.__arugula.client.state!.sessions.map((s) => s.id));
  await intent(page, { op: "new_session", name, from_pane: null });
  await expect.poll(() => page.evaluate((b) => window.__arugula.client.state!.sessions.some((s) => !b.includes(s.id)), before)).toBe(true);
  const id = await page.evaluate((b) => window.__arugula.client.state!.sessions.find((s) => !b.includes(s.id))!.id, before);
  await expect.poll(() => session(page)).toBe(id);
  return id;
}

/** Put the agent block `id` on its card, #14 on Launch, as an agent
 * started from the card is. */
export async function onCard(page: Page, id: PaneId) {
  await page.evaluate(
    async ({ id, P, MINE }) => {
      const body = { issue: `#${MINE.number}`, boards: [{ project: P, board: MINE.board, title: "Launch", row: MINE.row }] };
      await fetch(`/api/blocks/${id}/call/set_work`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    },
    { id, P, MINE },
  );
}

/** The app (./app-page.tsx) at `path` (from /p/…), every session on the
 * daemon in Game night first (or only those named in `only`, the rest in
 * Priya's own project), and the teammates' machines beside it. */
export async function inApp(page: Page, path: string, fleet = true, only?: string[]) {
  await open(page);
  await inProject(page, P, "Game night");
  if (only)
    await page.evaluate(
      ({ only, PERSONAL }) => {
        const c = window.__arugula.client;
        for (const s of c.state!.sessions) if (!only.includes(s.name)) c.intent({ op: "set_session_project", session: s.id, project: { id: PERSONAL, name: "Priya" } });
      },
      { only, PERSONAL },
    );
  const host = await page.evaluate(async () => ((await (await fetch("/api/hosts")).json()) as { this: string }).this);
  // Launch is led by Priya's agent, once there is one.
  const agent = await page.evaluate(() => window.__arugula.client.state!.panes.find((p) => p.type === "agent")?.id);
  const lead = agent === undefined ? null : { machine: HERE, name: host, session: "launch", pane: agent };
  await page.evaluate((l) => sessionStorage.setItem("shots.lead", JSON.stringify(l)), lead);
  const body = await fixturePage("../screenshots/app-page.tsx");
  await page.route(/\/p\/prj_/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
  // Chat and Issues load no machines.
  if (!fleet) return;
  await page.waitForFunction(() => !!(window as unknown as { __app?: unknown }).__app, null, { timeout: 30_000 });
  await page.evaluate(() => (window as unknown as { __shots: { machines(): void } }).__shots.machines());
}

/** The app on pane `pane`'s machine page, at that pane. */
export async function atPane(page: Page, pane: PaneId) {
  await inApp(page, `/p/${P}/machines?pane=${pane}`);
  await expect(paneEl(page, pane)).toBeVisible({ timeout: 20_000 });
  await settled(page, 1500);
}

/** A pane's text, in the app. */
export const appText = (page: Page, pane: PaneId) => page.evaluate((p) => (window as unknown as { __app: { text(p: number): string } }).__app.text(p), pane);

export const settled = async (page: Page, ms = 800) => {
  await page.mouse.move(0, 0);
  await page.waitForTimeout(ms);
};

/** The agent block on the daemon, started now if there's none yet. */
export async function agentBlock(page: Page): Promise<PaneId> {
  return page.evaluate(async () => {
    const c = window.__arugula.client;
    const a = c.state!.panes.find((p) => p.type === "agent");
    if (a) return a.id;
    const from = c.tabView()!.layout.panes[0][0];
    const config = { agent: "acp", command: "demo-agent", prompt: "fix the flaky session test" };
    const r = await fetch("/api/blocks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ type: "agent", config, from_pane: from }) });
    return (await r.json()).block;
  });
}
