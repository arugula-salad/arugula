// The browser's e2e code against Rust's (`crates/e2e/examples/interop.rs`):
// the same join codes and MACs, and a channel carrying every message kind.
// What a browser's device key signed went with device keys (#1007).
//   just e2e-interop    (or: node --experimental-strip-types e2e-interop.ts)

import { execFileSync, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { hex, joinCode, oneClickMac, splitJoinCode, type Cert } from "./src/shell/e2e/cert.ts";
import { daemonNow, E2ESocket, readWelcome } from "./src/shell/e2e/channel.ts";
import { newKeyPair, publicRaw } from "./src/shell/e2e/noise.ts";
import { blockRoutesLabel } from "./src/shell/blocks/block-route.ts";
import { blockOrigin, blockSrc, credsFor, frameAllow, heard, isWebKit, type Framed } from "./src/shell/blocks/through-control.ts";
import { hello as blockHello } from "./src/shell/block/channel.ts";
import { workerDirectBlocked } from "./src/shell/block/lna.ts";

const bin = process.env.INTEROP_BIN ?? "../target/debug/examples/interop";
let failed = 0;
const check = (what: string, ok: boolean, detail = "") => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? `: ${detail}` : ""}`);
  if (!ok) failed++;
};

// 1. Rust's join code for its daemon's certificate, recomputed here.
const fx = JSON.parse(execFileSync(bin, ["fixtures"]).toString());
check("same join code", (await joinCode(fx.daemon)) === fx.joinCode, fx.joinCode);

// 1b. The same from the vectors checked in (crates/e2e/fixtures, #200),
// which an implementation with no Rust toolchain checks itself against.
{
  const v = JSON.parse(readFileSync(new URL("../crates/e2e/fixtures/certs.json", import.meta.url), "utf8"));
  check("checked-in vectors: the join code", (await joinCode(v.daemon)) === v.joinCode, v.joinCode);
}

// 1c. A one-click Add's MAC under the join secret (#760, aru-141): the
// same answer as Rust's `one_click_macs` (crates/e2e/src/cert.rs).
{
  const c = { v: 1, account: "", device: "fedcba9876543210", kind: "daemon", name: "box", noise: "aa", sign: "bb", created: 0, approver: "", sig: "" } as Cert;
  const oneClick = "a0c62e0470fc67adc99f47c76c949e79b2fea69157a992ffd89425de570bfd21";
  check("the one-click MAC", (await oneClickMac("ABCD-EFGH-JKMN-PQRS", "a1", c)) === oneClick);
  check("the one-click MAC without dashes", (await oneClickMac("ABCDEFGHJKMNPQRS", "a1", c)) === oneClick);
  const split = splitJoinCode("abcde-fghjk.abcd efgh jkmn pqrs");
  check("a whole code splits", split?.code === "ABCDE-FGHJK" && split.secret === "ABCD-EFGH-JKMN-PQRS", JSON.stringify(split));
}

// 3. Block grants (#1001): the hub's, for the block's own new key, and the
// frame contract's checks on who's asking.
{
  const daemon = { id: "fedcba9876543210", noise: "aa".repeat(32) };
  const now = 1_800_000_000_000;
  // The daemon's now comes from its clock and how long ago that was here,
  // never this device's wall clock.
  check("the daemon's now, from its clock", daemonNow({ now, at: 1000 }, 4000) === now + 3000 && daemonNow({ now, at: 5000 }, 4000) === now);
  const w = new TextEncoder();
  check("message 2's clock is read", readWelcome(w.encode('{"now":5}'), 7).clock?.now === 5 && readWelcome(new Uint8Array(), 0).clock === undefined);
  check("message 2's refusal is read", readWelcome(w.encode('{"ok":false,"refused":"expired","message":"the grant expired"}'), 0).refused === "the grant expired");
  // Route: the daemon directly where this page reached it so, except WebKit.
  const ua = {
    chrome: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36",
    safari: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    ios: "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/141.0 Mobile/15E148 Safari/604.1",
    gtk: "Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.0 Safari/605.1.15",
    firefox: "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
  };
  check("WebKit is Safari, iOS (any browser) and WebKitGTK", isWebKit(ua.safari) && isWebKit(ua.ios) && isWebKit(ua.gtk) && isWebKit(ua.chrome, true));
  check("…and not Chrome or Firefox", !isWebKit(ua.chrome) && !isWebKit(ua.firefox));
  const asked: string[][] = [];
  const hub = { grant: async (m: string, b: string, k: string) => (asked.push([m, b, k]), "h.u.b") };
  const noHub = { grant: async () => Promise.reject(new Error("Arugula cloud gave no grant for this block: HTTP 404")) };
  const client = (direct: string | null, grants: typeof hub | null = hub, takes = true) => ({
    blockDomain: () => "arugula.run",
    e2e: { daemon, blockGrants: grants ?? undefined },
    takesBlockGrants: () => takes,
    daemonClock: () => ({ now, at: performance.now() }),
    directE2E: () => direct,
  });
  const direct = "wss://box.example.ts.net/e2e";
  check("direct in Chrome when the page is", (await credsFor(client(direct), "42", ua.chrome, false)).route === direct);
  check("the relay in WebKit", (await credsFor(client(direct), "42", ua.safari, false)).route === "relay" && (await credsFor(client(direct), "42", ua.ios, false)).route === "relay");
  check("the relay when the page is relayed", (await credsFor(client(null), "42", ua.chrome, false)).route === "relay");
  const noClock = { ...client(null), daemonClock: () => undefined };
  check("no grant without the daemon's clock", await credsFor(noClock, "42", ua.chrome, false).then(() => false, () => true));
  // #1001: the hub's grant, for this block and the new key.
  asked.length = 0;
  const h = await credsFor(client(null), "42", ua.chrome, false);
  check("the hub's grant, for this block and this key", h.token === "h.u.b" && h.key.pub.length === 64 && h.key.pkcs8.byteLength > 32 && JSON.stringify(asked[0]) === JSON.stringify([daemon.id, "42", h.key.pub]));
  check("…sent as a block token", JSON.stringify(blockHello(h)) === '{"block_token":"h.u.b"}');
  check("no hub grant: the hub's reason", await credsFor(client(null, noHub), "42", ua.chrome, false).then(() => "", (e: Error) => e.message).then((m) => m.includes("HTTP 404")));
  check("none at all: said", await credsFor(client(null, null), "42", ua.chrome, false).then(() => "", (e: Error) => e.message).then((m) => m.includes("no grants")));
  check("a daemon from before them: update it", await credsFor(client(null, hub, false), "42", ua.chrome, false).then(() => "", (e: Error) => e.message).then((m) => m.includes("update it")));
  // Origins and addresses.
  const origin = blockOrigin("0123456789abcdef0123456789abcdef", "arugula.run", { protocol: "https:", port: "" });
  check("a block's origin", origin === "https://b-0123456789abcdef0123456789abcdef.arugula.run", origin);
  check("…on a local control's port", blockOrigin("ab", "blocks.localhost", { protocol: "http:", port: "7690" }) === "http://b-ab.blocks.localhost:7690");
  check("a port's address moves to it", blockSrc("http://b-4-k.localhost:7701/app?x=1#h", origin) === `${origin}/app?x=1#h`);
  check("…and a path", blockSrc("/", origin) === `${origin}/`);
  const payload = '[["openFile","vscode-remote://b-4-k.localhost:7701/src/a%20b.rs:3"],["gotoLineMode","true"]]';
  const ed = new URL(blockSrc(`http://b-4-k.localhost:7701/?workspace=%2Fw%2Fx.code-workspace&payload=${encodeURIComponent(payload)}`, origin));
  check(
    "an editor's file opens on the block origin's remote",
    ed.origin === origin && ed.searchParams.get("workspace") === "/w/x.code-workspace" && ed.searchParams.get("payload") === payload.replace("b-4-k.localhost:7701", new URL(origin).host),
    ed.searchParams.get("payload") ?? "",
  );
  const noHost = new URL(blockSrc(`/?folder=%2Fr&payload=${encodeURIComponent('[["openFile","vscode-remote:///r/a.rs"]]')}`, origin));
  check("…a daemon with no block site of its own too", noHost.searchParams.get("payload") === `[["openFile","vscode-remote://${new URL(origin).host}/r/a.rs"]]`);
  // Who's answered: a frame this page made, at the origin it gave it.
  const winA = { name: "a" };
  const winB = { name: "b" };
  const fA: Framed = { frame: { contentWindow: winA }, origin, creds: async () => h, failed: () => {}, routed: () => {} };
  const fB: Framed = { frame: { contentWindow: winB }, origin: "https://b-ffff.arugula.run", creds: async () => h, failed: () => {}, routed: () => {} };
  const msg = (data: unknown, source: unknown = winA, o = origin) => heard([fA, fB], { source, origin: o, data });
  const hello = { arugula: "arugula-block", v: 1, ask: "hello" };
  check("a frame's hello is answered, for that frame", msg(hello)?.from === fA);
  check("…and its renew", msg({ ...hello, ask: "renew" })?.from === fA);
  check("…and its failure heard", (msg({ arugula: "arugula-block", v: 1, failed: "no service workers" })?.said as { failed?: string }).failed === "no service workers");
  check("a window this page didn't frame isn't", msg(hello, { name: "stranger" }) === null);
  check("nor a frame at another origin than it was given", msg(hello, winA, "https://evil.example") === null);
  check("nor one frame claiming another block's origin", msg(hello, winA, fB.origin) === null);
  check("another block's frame gets its own", msg(hello, winB, fB.origin)?.from === fB);
  check("nor an untagged or other-version message", msg({ ask: "hello" }) === null && msg({ ...hello, v: 2 }) === null && msg({ ...hello, ask: "steal" }) === null);
  check("nor one with no source", msg(hello, null) === null);
  // Which way a block's channel went (PR 5): the same checks.
  const routed = { arugula: "arugula-block", v: 1, route: "relayed" };
  const said = (m: unknown, source: unknown = winA, o = origin) => (msg(m, source, o)?.said as { route?: string } | undefined)?.route;
  check("a frame's route is heard, for that frame", said(routed) === "relayed" && msg(routed)?.from === fA && said({ ...routed, route: "direct" }) === "direct");
  check("…and another block's for its own", msg(routed, winB, fB.origin)?.from === fB);
  check("a route from a window this page didn't frame isn't", msg(routed, { name: "stranger" }) === null && msg(routed, null) === null);
  check("…nor from another origin, or another block's", msg(routed, winA, "https://evil.example") === null && msg(routed, winA, fB.origin) === null);
  check(
    "…nor an untagged, other-version or unknown route",
    msg({ route: "relayed" }) === null && msg({ ...routed, v: 2 }) === null && msg({ ...routed, route: "teleport" }) === null && msg({ ...routed, route: 1 }) === null,
  );
  // …and why not direct, and whether it's the pages' own channel (#849).
  const why = (m: unknown) => msg(m)?.said as { route?: string; why?: string; ws?: boolean } | undefined;
  check("a route's reason is heard", why({ ...routed, why: "couldn't connect (after 3 ms)" })?.why === "couldn't connect (after 3 ms)" && why(routed)?.why === undefined);
  check("…cut short, and only a string", (why({ ...routed, why: "x".repeat(900) })?.why ?? "").length === 300 && why({ ...routed, why: 7 })?.why === undefined);
  check("the pages' own channel is told apart", why({ ...routed, route: "direct", ws: true })?.ws === true && why({ ...routed, ws: "yes" })?.ws === undefined);
  // Chrome's Local Network Access: the frame is allowed it, its worker
  // can't have it from Chrome 147 (WebSockets checked) on.
  check("a frame is allowed the local network", frameAllow(undefined) === "local-network; local-network-access" && frameAllow("clipboard-read") === "clipboard-read; local-network; local-network-access");
  const chrome = (v: number) => ua.chrome.replace("141.0.0.0", `${v}.0.0.0`);
  check("Chrome's worker skips a direct route", workerDirectBlocked(chrome(147)) !== null && workerDirectBlocked(chrome(153)) !== null);
  check("…not before 147, nor Firefox or WebKit", workerDirectBlocked(chrome(146)) === null && workerDirectBlocked(ua.firefox) === null && workerDirectBlocked(ua.safari) === null);
  check("the host menu sums blocks' routes", blockRoutesLabel([]) === null && blockRoutesLabel(["relayed", "relayed"]) === "Blocks: relayed");
  check(
    "…in the button's words",
    blockRoutesLabel(["relayed", "direct", "own site"]) === "Blocks: 1 direct, 1 relayed, 1 on its own block site" && blockRoutesLabel(["own site"]) === "Blocks: the machine's own block site",
    String(blockRoutesLabel(["relayed", "direct", "own site"])),
  );
}

// 4. A channel to a Rust responder, opened with a static key of its own
// (as a read-only link's), then with machine tokens.
const own = { noise: await newKeyPair("X25519", false, ["deriveBits"]) };
const ownPub = hex(await publicRaw(own.noise.publicKey));
const child = spawn(bin, ["responder", "127.0.0.1:0"]);
const [addr, id, noise] = await new Promise<string[]>((r) => child.stdout.once("data", (d) => r(d.toString().trim().split(" "))));
try {
  const sock = await E2ESocket.connect([{ url: `ws://${addr}/`, timeoutMs: 2000 }], { id, noise }, own);
  const texts: string[] = [];
  const bins: Uint8Array[] = [];
  sock.onText = (t) => texts.push(t);
  sock.onBinary = (b) => bins.push(b);
  sock.start();
  check("the daemon's clock came in message 2", !!sock.clock && Math.abs(sock.clock.now - Date.now()) < 60_000, JSON.stringify(sock.clock));
  sock.sendText('{"type":"attach"}');
  const big = Uint8Array.from({ length: 100_000 }, (_, i) => i % 251);
  sock.sendBinary(big);
  const res = await sock.request("POST", "/api/run?x=1", { cmd: "ls" });
  await new Promise((r) => setTimeout(r, 200));
  check("text echoed", texts[0] === '{"type":"attach"}');
  check("100 KB binary echoed in chunks", bins[0]?.length === big.length && bins[0].every((b, i) => b === big[i]));
  const j = res.json<{ method: string; path: string; len: number }>();
  check("request answered", res.status === 201 && j.method === "POST" && j.path === "/api/run?x=1" && j.len === 12, JSON.stringify(j));
  sock.close();
  // A wrong daemon id (the relay splicing us elsewhere) fails the handshake.
  const wrong = await E2ESocket.connect([{ url: `ws://${addr}/`, timeoutMs: 2000 }], { id: "0000000000000000", noise }, own).then(
    () => false,
    () => true,
  );
  check("wrong daemon refused", wrong);

  // 4b. Machine tokens (aru-141): message 1 carries the token, under a
  // static key made for the channel; a token the daemon refused is
  // replaced by a fresh one, once, on the same way; and a way that never
  // got as far as message 1 leaves its token for the next.
  const asked: string[] = [];
  const tokens = (...give: string[]) => ({
    token: async (d: string) => {
      asked.push(d);
      const t = give.shift();
      if (!t) throw new Error("no more tokens");
      return t;
    },
  });
  const via = async (cred: ReturnType<typeof tokens>, routes = [{ url: `ws://${addr}/`, timeoutMs: 2000 }]) => {
    const s = await E2ESocket.connect(routes, { id, noise }, cred);
    const j = (await s.request("GET", "/who")).json<{ token: string | null; who: string }>();
    s.close();
    return j;
  };
  const one = await via(tokens("tok-1"));
  check("a token channel carries its token in message 1", one.token === "tok-1" && asked.length === 1 && asked[0] === id, JSON.stringify(one));
  check("…under a key that isn't the link's", one.who !== ownPub);
  const two = await via(tokens("tok-2"));
  check("…and a new key for each channel", two.who !== one.who && two.token === "tok-2");
  asked.length = 0;
  const again = await via(tokens("spent-1", "tok-3"));
  check("a refused token is replaced and tried again", again.token === "tok-3" && asked.length === 2, JSON.stringify({ again, asked }));
  const twice = await E2ESocket.connect([{ url: `ws://${addr}/`, timeoutMs: 2000 }], { id, noise }, tokens("spent-1", "spent-2", "tok-4")).then(
    () => "let in",
    (e: Error & { code?: string; byDaemon?: boolean }) => (e.byDaemon && e.code === "machine-token" ? "refused" : e.message),
  );
  check("…once: refused again, it stops for now", twice === "refused", twice);
  asked.length = 0;
  const dead = { url: "ws://127.0.0.1:9/", timeoutMs: 500 };
  const kept = await via(tokens("tok-5", "tok-6"), [dead, { url: `ws://${addr}/`, timeoutMs: 2000 }]);
  check("a way that never sent message 1 leaves its token for the next", kept.token === "tok-5" && asked.length === 1, JSON.stringify({ kept, asked }));
  const none = await E2ESocket.connect([{ url: `ws://${addr}/`, timeoutMs: 2000 }], { id, noise }, {
    token: () => Promise.reject(Object.assign(new Error("signed out"), { noToken: true })),
  }).then(
    () => "let in",
    (e: Error) => e.message,
  );
  check("no token from control: no way is tried", none === "signed out", none);
  check("a refusal's code is read", readWelcome(new TextEncoder().encode('{"ok":false,"refused":"machine-token","message":"expired"}'), 0).code === "machine-token");
} finally {
  child.kill();
}
process.exit(failed ? 1 : 0);
