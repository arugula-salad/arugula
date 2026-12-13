import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "@playwright/test";
// First, before any module below sets ARUGULA_* for the run (#682).
import "./e2e/scrub-env.ts";
// Loopback callers show the daemon's local token: every daemon of the run
// shares one, and so one page key, which browsers carry as a header.
import { labs } from "./e2e/labs.ts";
import { keyHeaders } from "./e2e/local-token.ts";

// Directories for the run, made once (workers load this config too, and
// inherit them) and removed when the runner exits, after the daemon (#62).
const made: string[] = [];
function runDir(env: string, prefix: string): string {
  if (!process.env[env]) made.push((process.env[env] = mkdtempSync(join(tmpdir(), prefix))));
  return process.env[env]!;
}
process.on("exit", () => {
  for (const d of made) rmSync(d, { recursive: true, force: true });
});

// Daemons the tests start register as Claude Code's IDE (M28) here, not in
// ~/.claude/ide: every spec's daemon inherits this (workers too).
runDir("ARUGULA_CLAUDE_IDE_DIR", "arugula-e2e-ide-");

// M33: the daemon lists Claude Code conversations from a Claude directory
// of the run's own (conversations.spec.ts seeds it), and Claude Code's
// adapter is the fake ACP agent, so no test reaches a real Claude.
mkdirSync(join(runDir("CLAUDE_CONFIG_DIR", "arugula-e2e-claude-"), "sessions"), { recursive: true });
// Codex's sessions too, from a Codex home of the run's own, never the
// person's ~/.codex (conversations.spec.ts seeds it).
runDir("CODEX_HOME", "arugula-e2e-codex-");
runDir("FAKE_ACP_DIR", "arugula-e2e-fake-acp-");
{
  const bin = join(runDir("ARUGULA_AGENTS_DIR", "arugula-e2e-agents-"), "claude/node_modules/.bin");
  mkdirSync(bin, { recursive: true });
  const fake = fileURLToPath(new URL("../crates/daemon/tests/fake_acp.py", import.meta.url));
  writeFileSync(join(bin, "claude-agent-acp"), `#!/bin/sh\nexec python3 ${fake} "$@"\n`);
  chmodSync(join(bin, "claude-agent-acp"), 0o755);
  // Continue here runs `claude --resume` or `codex resume` in a pane:
  // stand-ins on the daemon's PATH that say what they were asked and wait,
  // never the person's own Claude Code or Codex.
  const path = runDir("ARUGULA_E2E_CLAUDE_DIR", "arugula-e2e-claude-bin-");
  for (const agent of ["claude", "codex"]) {
    writeFileSync(join(path, agent), `#!/bin/sh\necho "${agent} $*"\nexec cat >/dev/null\n`);
    chmodSync(join(path, agent), 0o755);
  }
  if (!process.env.PATH?.startsWith(`${path}:`)) process.env.PATH = `${path}:${process.env.PATH}`;
}

// #111: *Install* runs this stand-in npm, which "installs" an adapter as
// the fake ACP agent, so no test downloads one.
{
  const dir = runDir("ARUGULA_E2E_NPM_DIR", "arugula-e2e-npm-");
  const fake = fileURLToPath(new URL("../crates/daemon/tests/fake_acp.py", import.meta.url));
  writeFileSync(
    join(dir, "npm"),
    `#!/bin/sh\nwhile [ $# -gt 0 ]; do case "$1" in --prefix) p=$2; shift 2 ;; install|--*) shift ;; *) pkg=$1; shift ;; esac; done\n` +
      `name=\${pkg%@*}; bin=\${name##*/}\nmkdir -p "$p/node_modules/.bin" "$p/node_modules/$name"\n` +
      `printf '{"version": "%s"}\\n' "\${pkg##*@}" >"$p/node_modules/$name/package.json"\n` +
      `printf '#!/bin/sh\\nexec python3 ${fake} "$@"\\n' >"$p/node_modules/.bin/$bin"\nchmod +x "$p/node_modules/.bin/$bin"\necho "added 1 package"\n`,
  );
  chmodSync(join(dir, "npm"), 0o755);
  process.env.ARUGULA_NPM = join(dir, "npm");
}

// M36: forge blocks read through a stand-in `tea` (and, M38, `gh`) on the daemon's PATH,
// never the person's own: its logins are whatever forge.spec.ts writes
// (its fake Forgejo), and its credential helper hands out a fixed token.
{
  const tea = runDir("ARUGULA_E2E_TEA_DIR", "arugula-e2e-tea-");
  if (!existsSync(join(tea, "logins.json"))) writeFileSync(join(tea, "logins.json"), "[]");
  writeFileSync(
    join(tea, "tea"),
    `#!/bin/sh\nd='${tea}'\ncase "$1 $2" in\n  "logins list") cat "$d/logins.json" ;;\n  "login helper") cat >/dev/null; echo username=jhgaylor; echo password=e2e-forge-token ;;\n  *) exit 2 ;;\nesac\n`,
  );
  chmodSync(join(tea, "tea"), 0o755);
  // M38: and a stand-in `gh`, whose `auth token` hands out a fixed token
  // for the hosts in gh-hosts (forge-github.spec.ts's fake GitHub), as the
  // real one has a login only for some hosts.
  if (!existsSync(join(tea, "gh-hosts"))) writeFileSync(join(tea, "gh-hosts"), "");
  writeFileSync(
    join(tea, "gh"),
    `#!/bin/sh\nd='${tea}'\ncase "$1 $2" in\n  "auth token") grep -qx -- "$4" "$d/gh-hosts" || exit 1; echo e2e-github-token ;;\n  *) exit 2 ;;\nesac\n`,
  );
  chmodSync(join(tea, "gh"), 0o755);
  // M39: and a stand-in `glab` beside it, whose default host (and the one
  // it has a token for) is whatever forge-gitlab.spec.ts writes to
  // glab-host: none, so a GitLab block reads anonymously, until it does.
  writeFileSync(
    join(tea, "glab"),
    `#!/bin/sh\nd='${tea}'\nh=$(cat "$d/glab-host" 2>/dev/null)\ncase "$1 $2 $3" in\n  "config get host") echo "$h" ;;\n  "config get token") [ -n "$h" ] && [ "$5" = "$h" ] && echo e2e-gitlab-token ;;\nesac\nexit 0\n`,
  );
  chmodSync(join(tea, "glab"), 0o755);
  if (!process.env.PATH?.startsWith(`${tea}:`)) process.env.PATH = `${tea}:${process.env.PATH}`;
  process.env.ARUGULA_FORGE_POLL_MS ??= "300,1500";
}

{
  // M44: a worn agent's variables never reach the person's Infisical or
  // gh (and its bundle goes in the run's own cache: the daemon's command).
  process.env.ARUGULA_INFISICAL_BIN = "/bin/false";
  process.env.ARUGULA_GH_BIN = "/bin/false";
  // #145: no `chant audit --agents` of the person's agent config, so every
  // screen rule set runs whatever is configured on the host.
  process.env.ARUGULA_CHANT = "";
}

// The suite's daemons have `labs` in flags.json (e2e/labs.ts), which turns on
// what a stranger doesn't get: the shared one here, and the ones the specs
// start. `labs-off.spec.ts` starts one without it, and is the proof of the default.
labs(runDir("ARUGULA_E2E_STATE", "arugula-e2e-"));

// By default runs against a throwaway debug daemon on 7683 (which serves
// web/dist from disk), driving the system Chrome (E2E_CHROMIUM=1: Playwright's
// own Chromium, for machines without Chrome, like CI's; the full build, as the
// headless shell denies notifications whatever's granted); `*.webkit.spec.ts` drive
// Playwright's WebKit (#94: Safari's engine, where device keys behave
// differently), which needs `pnpm exec playwright install webkit`. Set E2E_BASE_URL to test a
// daemon that is already running, e.g. through `tailscale serve`.
// E2E_PORT runs it elsewhere (beside another worktree's run, say).
const port = Number(process.env.E2E_PORT) || 7683;
const external = process.env.E2E_BASE_URL || undefined;
// M40: forge webhooks reach the test daemon on its own port.
if (!external) process.env.ARUGULA_FORGE_HOOK_BASE ??= `http://127.0.0.1:${port}`;
// E2E_DAEMON_LOG=/path/to/file keeps the test daemon's debug log.
const log = process.env.E2E_DAEMON_LOG ? ` >>${process.env.E2E_DAEMON_LOG} 2>&1` : "";

// CI splits the specs (#287): E2E_SET=perf runs only those that time things
// (the frame rates, and editors.spec's times to a file, reported against
// 3 s), on a host with nothing else of the run on it, E2E_SET=rest
// everything else, sharded across runners. E2E_SET=stack is the spec that
// needs a test stack box of its own, which only `just testnet-editors`
// runs (by path): kept out of rest, where it would only skip.
const SETS: Record<string, RegExp> = {
  stack: /editor-remote-ssh\.spec\.ts$/,
  perf: /(swarm-fps|editors)\.spec\.ts$/,
};
const set = process.env.E2E_SET;
const WEBKIT = /\.webkit\.spec\.ts$/;
const chrome = set && SETS[set] ? { testMatch: SETS[set] } : { testIgnore: set === "rest" ? [WEBKIT, ...Object.values(SETS)] : WEBKIT };

// The quarantined specs (chant.workspace.json's ci.green.quarantine,
// docs/testing.md "Quarantine"), as chant prints the e2e phase's pattern:
// CI's runs leave them out; E2E_QUARANTINED=1 runs only them, as
// quarantine-nightly.yml does. A run of your own runs them with the rest.
// Asked once, before the workers start: they inherit it.
function quarantined(only: boolean): RegExp {
  const env = only ? "E2E_QUARANTINE_ONLY" : "E2E_QUARANTINE";
  process.env[env] ??= execFileSync(
    fileURLToPath(new URL("../scripts/chant", import.meta.url)),
    ["ci", "quarantine", "filter", "--phase", "e2e", "--runner", "playwright", ...(only ? ["--only"] : [])],
    { cwd: fileURLToPath(new URL("..", import.meta.url)), encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] },
  ).trim();
  return new RegExp(process.env[env]!);
}
const quarantine = process.env.E2E_QUARANTINED
  ? { grep: quarantined(true) }
  : process.env.CI
    ? { grepInvert: quarantined(false) }
    : {};

export default defineConfig({
  testDir: "e2e",
  ...quarantine,
  timeout: 30_000,
  // CI's hosts run other jobs beside the specs (#287): an expectation gets
  // longer there, and a spec that fails once runs again, reported as flaky.
  expect: { timeout: process.env.CI ? 10_000 : 5_000 },
  retries: 0,
  repeatEach: 25, // DIAG #2259: do not merge
  fullyParallel: false,
  workers: 1,
  // E2E_TIMINGS: also a JSON report there, which check.yml keeps so
  // `just e2e-durations` can weigh its shards (scripts/e2e-shard.mjs, #868).
  ...(process.env.E2E_TIMINGS ? { reporter: [["dot"], ["json", { outputFile: process.env.E2E_TIMINGS }]] as const } : {}),
  use: {
    baseURL: external ?? `http://127.0.0.1:${port}`,
    viewport: { width: 1000, height: 640 },
    extraHTTPHeaders: keyHeaders,
    // Only a failed spec leaves a picture, in test-results/: CI uploads it.
    screenshot: "only-on-failure",
  },
  projects: [
    // Chrome hands a granted notification to the desktop over the session's
    // D-Bus, and geek's CI runners run in the person's session: pointed at
    // no bus, it keeps them to itself (getNotifications still sees them).
    {
      name: "chrome",
      use: {
        channel: process.env.E2E_CHROMIUM ? "chromium" : "chrome",
        launchOptions: { env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: "unix:path=/nonexistent" } },
      },
      ...chrome,
    },
    // The stack's and the frame rates' specs are all Chrome's.
    { name: "webkit", use: { browserName: "webkit" }, testMatch: set && SETS[set] ? /^$/ : WEBKIT },
  ],
  webServer: external
    ? undefined
    : {
        // Only the daemon's cache: Playwright keeps its browsers in XDG_CACHE_HOME.
        command: `XDG_CACHE_HOME="${runDir("ARUGULA_E2E_CACHE", "arugula-e2e-cache-")}" RUST_LOG=arugulad=debug,arugula_mux=debug ../target/debug/arugulad --listen 127.0.0.1:${port} --shell "bash --norc --noprofile" --no-manager-env --state-dir "${runDir("ARUGULA_E2E_STATE", "arugula-e2e-")}"${log}`,
        url: `http://127.0.0.1:${port}/`,
        reuseExistingServer: false,
        stdout: "ignore",
        stderr: "ignore",
      },
});
