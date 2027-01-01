// aru-141 (#997): a browser works on its machine with machine tokens; it
// has no device key (#1007). Signed in to control (a stand-in, routed on
// the page), with an account from before that has a device, it doesn't ask
// to be approved: it lists the machine from the directory's Noise key, asks
// control for a token, and opens a channel to the real daemon with it. The daemon is joined to a stand-in control that publishes
// the issuer's key; the first token it's handed has run out, so the page
// asks for a fresh one and tries again. The daemon's own checks are
// crates/arugulad/tests/integration/machine_tokens.rs.

import { spawn, type ChildProcess } from "node:child_process";
import { createHash, createPrivateKey, generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { createServer, type Server } from "node:http";
import { mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { ANY, daemonPort, listen } from "./ports";
import { labs } from "./labs";
import { controlPanel, ready, run } from "./helpers";
import { keyHeaders } from "./local-token";
import { hex, joinCode, oneClickMac, type Cert } from "../src/shell/e2e/cert.ts";

// Control's routes are on the page, and a service worker would take them.
test.use({ serviceWorkers: "block" });

const b64 = (b: Uint8Array | string) => Buffer.from(b).toString("base64url");
const raw = (k: { export(o: { format: "jwk" }): { d?: string; x?: string } }, part: "d" | "x") => hex(new Uint8Array(Buffer.from(k.export({ format: "jwk" })[part]!, "base64url")));

/** A device's keys as Rust makes them (`DeviceKeys`): X25519 and Ed25519,
 * their public halves hex, and its id (`keys::device_id`). */
function newKeys() {
  const nk = generateKeyPairSync("x25519");
  const sk = generateKeyPairSync("ed25519");
  const noise = raw(nk.publicKey, "x");
  const signPub = raw(sk.publicKey, "x");
  const id = createHash("sha256")
    .update(Buffer.concat([Buffer.from("illogical device id"), Buffer.from(noise, "hex"), Buffer.from(signPub, "hex")]))
    .digest("hex")
    .slice(0, 16);
  return { nk, sk, noise, signPub, id };
}

/** `Cert::body`, signed by `by`: what the daemon's stand-in control hands
 * it as the account's trust (crates/e2e/src/cert.rs). */
const signedCert = (c: Omit<Cert, "sig">, by: ReturnType<typeof newKeys>): Cert => {
  const body =
    `illogical device v1\naccount ${c.account}\ndevice ${c.device}\nkind ${c.kind}\nname ${c.name}\n` +
    `noise ${c.noise}\nsign ${c.sign}\ncreated ${c.created}\napprover ${c.approver}\n`;
  return { ...c, sig: sign(null, Buffer.from(body), by.sk.privateKey).toString("hex") };
};

/** A machine waiting to join, with its code. */
const waiting = async (kind: Cert["kind"], name: string) => {
  const k = newKeys();
  const c: Cert = { v: 1, account: "", device: k.id, kind, name, noise: k.noise, sign: k.signPub, created: Date.now(), approver: "", sig: "" };
  return { c, code: await joinCode(c) };
};

let state = "";
let daemon: ChildProcess | undefined;
let control: Server | undefined;
let controlUrl = "";
let origin = "";
let machine = { id: "", noise: "" };
const issuer = generateKeyPairSync("ed25519");
let rootDevice = "";
/** The issuer's public keys, as control publishes them. */
const jwks = () => ({ keys: [{ kty: "OKP", crv: "Ed25519", kid: "k1", alg: "EdDSA", use: "sig", x: issuer.publicKey.export({ format: "jwk" }).x }] });

test.beforeAll(async () => {
  state = labs(mkdtempSync(join(tmpdir(), "arugula-e2e-tokens-")));
  // The machine's keys, made here so its id and certificate can be.
  const m = newKeys();
  writeFileSync(join(state, "daemon.key"), `illogical-device-key 1\nnoise ${raw(m.nk.privateKey, "d")} ${m.noise}\nsign ${raw(m.sk.privateKey, "d")}\n`, { mode: 0o600 });
  machine = { id: m.id, noise: m.noise };

  // The account's first device from before (#1007), which approved the
  // machine (and never this browser).
  const root = newKeys();
  rootDevice = root.id;
  const rootCert = signedCert({ v: 1, account: "a1", device: root.id, kind: "browser", name: "laptop", noise: root.noise, sign: root.signPub, created: 1, approver: root.id }, root);
  const cert = signedCert({ v: 1, account: "a1", device: machine.id, kind: "daemon", name: "box", noise: m.noise, sign: m.signPub, created: 2, approver: root.id }, root);
  const certs = [rootCert, cert];

  // Control as the daemon sees it: its issuer's key, and the account's trust.
  const keys = jwks();
  control = createServer((req, res) => {
    const path = (req.url ?? "").split("?")[0];
    const body =
      path === "/control.json"
        ? { control: true, daemon_auth: 2 }
        : path === "/.well-known/jwks.json"
          ? keys
          : path === "/api/daemon/trust"
            ? { certs, revocations: [] }
            : path === "/api/daemon/push-subs"
              ? { subs: [] }
              : path === "/api/daemon/peers" || path === "/api/daemon/access"
                ? {}
                : null;
    res.writeHead(body ? 200 : 404, { "Content-Type": "application/json" });
    res.end(JSON.stringify(body ?? { error: "not here" }));
  });
  controlUrl = `http://127.0.0.1:${await listen(control)}`;
  writeFileSync(
    join(state, "control.json"),
    JSON.stringify({ url: controlUrl, trust: { account: "a1", root: root.id }, cert, certs, login: "me" }),
  );

  daemon = spawn(
    "../target/debug/arugulad",
    [
      ...["--listen", ANY, "--name", "box", "--state-dir", state],
      ...["--shell", "bash --norc --noprofile", "--no-manager-env", "--tailscale-socket", "/nonexistent/tailscaled.sock"],
    ],
    { stdio: ["ignore", openSync(join(state, "log"), "a"), openSync(join(state, "log"), "a")] },
  );
  origin = `http://127.0.0.1:${await daemonPort(state, daemon)}`;
  // Joined (its log, if it can't say).
  await expect
    .poll(async () => {
      try {
        const h = (await (await fetch(`${origin}/api/host`, { headers: keyHeaders })).json()) as { control_state?: { state?: string } };
        return h.control_state?.state ?? JSON.stringify(h).slice(0, 300);
      } catch {
        return `log: ${readFileSync(join(state, "log"), "utf8").slice(-1500)}`;
      }
    }, { timeout: 20_000 })
    .toBe("joined");
});

// A killed daemon can still be writing its state until it has exited: wait
// for it before removing the directory (ENOTEMPTY otherwise).
test.afterAll(async () => {
  if (daemon && daemon.exitCode === null && daemon.signalCode === null) {
    const exited = new Promise((r) => daemon!.once("exit", r));
    daemon.kill("SIGKILL");
    await exited;
  }
  control?.close();
  if (state) rmSync(state, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
});

/** A machine token as the hub signs one; `ago` seconds old. */
function token(ago = 0): string {
  const now = Math.floor(Date.now() / 1000) - ago;
  const claims = { iss: controlUrl, sub: "a1", aud: machine.id, use: "machine", role: "owner", name: "me", iat: now, exp: now + 300, jti: randomUUID() };
  const head = `${b64(JSON.stringify({ alg: "EdDSA", typ: "JWT", kid: "k1" }))}.${b64(JSON.stringify(claims))}`;
  return `${head}.${b64(sign(null, Buffer.from(head), createPrivateKey(issuer.privateKey.export({ format: "pem", type: "pkcs8" }))))}`;
}

test("a browser opens a pane with machine tokens", async ({ page }) => {
  const asked: string[] = [];
  const enrolled: string[] = [];
  // Control on the page's origin: signed in, the account has a device
  // already (so this browser would wait to be approved), and the
  // directory lists the machine with its Noise key (#994).
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    const method = r.request().method();
    if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } });
    if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [{ id: machine.id, name: "box", urls: [origin], online: true, last_seen: null, noise: machine.noise }] } });
    if (url.pathname === `/api/machines/${machine.id}/token` && method === "POST") {
      asked.push(method);
      // The first has run out: the machine refuses it, and the page asks again.
      const t = asked.length === 1 ? token(400) : token();
      return r.fulfill({ json: { token: t, expires: Math.floor(Date.now() / 1000) + 300, role: "owner" } });
    }
    if (url.pathname.startsWith("/api/devices") && method === "POST") enrolled.push(url.pathname);
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });

  await page.goto(`${origin}/`);
  await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
  await expect.poll(() => page.evaluate((id) => window.__arugula.client.e2e?.daemon.id === id && window.__arugula.client.connected, machine.id), { timeout: 20_000 }).toBe(true);
  // The machine refused the token that ran out, and let in the next.
  expect(asked.length).toBeGreaterThanOrEqual(2);
  expect(readFileSync(join(state, "log"), "utf8")).toMatch(/refused a channel's machine token.*expired/);
  expect(enrolled).toEqual([]);
  expect(await page.evaluate(() => window.__arugula.client.path)).toBe("direct");

  // A terminal, typed into: the token's owner role may.
  await expect.poll(() => page.evaluate(() => window.__arugula.client.state?.panes[0]?.id ?? null)).not.toBeNull();
  const pane = await page.evaluate(() => window.__arugula.client.active()!);
  await ready(page, pane);
  await run(page, pane, "echo token-$((6*7))", "token-42");
});

// #1007: no browser makes a device key any more, not even where control
// signs no tokens (a dev or test hub, which used to make the account's
// first browser its first device), and the keys and place a browser from
// before kept are deleted.
test("a browser makes no device key, and deletes one it kept from before", async ({ page }) => {
  const enrolled: string[] = [];
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ status: 404, json: { error: "no issuer" } }));
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: null, passkeys: 0 } });
    if (url.pathname.startsWith("/api/devices") && r.request().method() === "POST") enrolled.push(url.pathname);
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });
  const stored = () =>
    page.evaluate(
      () =>
        new Promise<string[]>((res, rej) => {
          const o = indexedDB.open("illogical-device", 1);
          o.onupgradeneeded = () => o.result.createObjectStore("kv");
          o.onerror = () => rej(o.error);
          o.onsuccess = () => {
            const q = o.result.transaction("kv", "readonly").objectStore("kv").getAllKeys();
            q.onsuccess = () => res((q.result as string[]).map(String).sort());
          };
        }),
    );

  await page.goto(`${origin}/`);
  await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
  await expect.poll(stored).not.toContain("keys");
  // What a browser from before kept, as it kept it.
  await page.evaluate(
    (origin) =>
      new Promise<void>((res, rej) => {
        const o = indexedDB.open("illogical-device", 1);
        o.onerror = () => rej(o.error);
        o.onsuccess = () => {
          const tx = o.result.transaction("kv", "readwrite");
          const kv = tx.objectStore("kv");
          kv.put({ id: "0123456789abcdef" }, "keys");
          kv.put({ control: origin, account: "a1" }, `enrollment:${origin}`);
          kv.put([], "worker-directory");
          tx.oncomplete = () => res();
        };
      }),
    origin,
  );
  await page.evaluate(() => localStorage.setItem("arugula.control.pins", '{"a2":"r"}'));
  await page.reload();
  await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
  // The worker's directory stays; the keys and the place go.
  await expect.poll(stored).toEqual(["worker-directory"]);
  expect(await page.evaluate(() => localStorage.getItem("arugula.control.pins"))).toBeNull();
  expect(enrolled).toEqual([]);
  await expect(page.locator("[data-waiting-line], [data-device-code], [data-recovery-code]")).toHaveCount(0);
});

// #1003: Getting started's link (`#join=CODE.SECRET`): the browser isn't
// asked to be approved, and adds the machine with one
// click, as the signed-in person: no certificate and no fingerprint, but a
// MAC under the link's secret over the account and the machine's keys,
// which the machine checks. With the code alone, it asks for the rest of
// the code before it offers Add.
for (const whole of [true, false]) {
  test(`a browser adds a machine's join in one click${whole ? "" : ", from the code and the rest typed"}`, async ({ page }) => {
    const enrolled: string[] = [];
    const added: unknown[] = [];
    // Another machine, waiting with its code.
    const { c: joining, code } = await waiting("daemon", "new-box");
    await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
    await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
    await page.route(/\/api\//, async (r) => {
      const url = new URL(r.request().url());
      const method = r.request().method();
      if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } });
      if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [{ id: machine.id, name: "box", urls: [origin], online: true, last_seen: null, noise: machine.noise }] } });
      if (url.pathname === "/api/teams") return r.fulfill({ json: { teams: [] } });
      if (url.pathname === `/api/joins/${code}` && method === "GET")
        return r.fulfill({ json: { code, cert: joining, urls: [], created: Date.now(), team: null, features: "presigned-invites,owner-moves,join-secret,owner-passkeys" } });
      if (url.pathname === `/api/joins/${code}/approve` && method === "POST") {
        added.push(r.request().postDataJSON());
        return r.fulfill({ json: { approved: true, daemon: joining.device } });
      }
      if (url.pathname.startsWith("/api/devices") && method === "POST") enrolled.push(url.pathname);
      return r.fulfill({ status: 404, json: { error: "not here" } });
    });

    await page.goto(whole ? `${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS` : `${origin}/#join=${code}`);
    await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
    const dialog = page.getByRole("dialog", { name: "Add a machine?" });
    await expect(dialog).toContainText("new-box asks to join your account.");
    await expect(dialog).not.toContainText(/fingerprint|Its key/);
    const add = dialog.locator("[data-approve-join]").filter({ hasText: /^Add$/ });
    if (whole) await expect(dialog.locator("[data-join-rest]")).toHaveCount(0);
    else {
      await expect(add).toBeDisabled();
      await dialog.locator("[data-join-whole]").fill("ABCD-EFGH-JKMN-PQRS");
    }
    await add.click();
    await expect(dialog).toBeHidden();
    // It stays shut (#1640: cloud's journey-j1 saw it stay open after Add).
    await page.waitForTimeout(600);
    await expect(dialog).toBeHidden();
    expect(added).toEqual([{ team: null, mac: await oneClickMac("ABCD-EFGH-JKMN-PQRS", "a1", joining) }]);
    expect(enrolled).toEqual([]);
  });
}

// Arugula #2160: a new account signs in from a machine's join link (the
// daemon page's Sign in, the desktop app's join): with no team to pick,
// the machine is added as the page comes back, with no dialog and no word
// of teams, and one line says so. Someone who can put it in a team still
// picks, in the dialog.
// Both ways back from signing in: a passkey's reload keeps the whole link;
// GitHub's comes back with the code alone (and Sign up's `?signup`), and
// `restoreInvite` puts the kept link back.
for (const [owner, via] of [
  [false, "passkey"],
  [false, "github"],
  [true, "passkey"],
] as const) {
  test(`signing in (${via}) from a machine's join link ${owner ? "with a team to pick still asks where it goes" : "adds it with one line, no dialog and no teams"}`, async ({ page }) => {
    const added: unknown[] = [];
    let signedIn = false;
    const { c: joining, code } = await waiting("daemon", "new-box");
    const team = {
      team: "tm1",
      pin: { team: "tm1", founder: "a1", founder_root: "-" },
      locked: false,
      role: "owner",
      roster: { v: 1, team: "tm1", name: "Crew", version: 1, at: 1, members: [{ account: "a1", root: "-", role: "owner", name: "Me" }], by: "", sig: "" },
      requests: [],
      names: { a1: "Me" },
      certs: {},
    };
    await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
    await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
    await page.route(/\/api\//, async (r) => {
      const url = new URL(r.request().url());
      const method = r.request().method();
      if (url.pathname === "/api/me")
        return signedIn ? r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } }) : r.fulfill({ status: 401, json: { error: "signed out" } });
      // No machine until it's added; then the real daemon stands in for it.
      if (url.pathname === "/api/directory")
        return r.fulfill({ json: { daemons: added.length ? [{ id: machine.id, name: "box", urls: [origin], online: true, last_seen: null, noise: machine.noise }] : [] } });
      if (url.pathname === `/api/machines/${machine.id}/token` && method === "POST") return r.fulfill({ json: { token: token(), expires: Math.floor(Date.now() / 1000) + 300, role: "owner" } });
      if (url.pathname === "/api/teams") return r.fulfill({ json: { teams: owner ? [team] : [] } });
      if (url.pathname === `/api/joins/${code}` && method === "GET")
        return r.fulfill({ json: { code, cert: joining, urls: [], created: Date.now(), team: null, features: "presigned-invites,owner-moves,join-secret,owner-passkeys" } });
      if (url.pathname === `/api/joins/${code}/approve` && method === "POST") {
        added.push(r.request().postDataJSON());
        return r.fulfill({ json: { approved: true, daemon: joining.device } });
      }
      return r.fulfill({ status: 404, json: { error: "not here" } });
    });

    // Signed out: the gate says what the link is for.
    await page.goto(`${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS`);
    await expect(page.locator("[data-why=join]")).toHaveText("Sign in to add this machine.");
    signedIn = true;
    if (via === "passkey") await page.reload();
    else {
      await page.goto("about:blank");
      await page.goto(`${origin}/?signup#join=${code}`);
    }
    await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
    const dialog = page.getByRole("dialog", { name: "Add a machine?" });
    if (owner) {
      await expect(dialog.locator("[data-join-to]")).toBeVisible();
      expect(added).toEqual([]);
      return;
    }
    await expect.poll(() => added.length).toBe(1);
    expect(added).toEqual([{ team: null, mac: await oneClickMac("ABCD-EFGH-JKMN-PQRS", "a1", joining) }]);
    await expect(page.locator("[data-added-note=new-box]")).toHaveText("new-box is on your account now: open it from any browser or phone you sign in on.");
    await expect(dialog).toHaveCount(0);
    await expect(page.locator("[data-not-in-team]")).toHaveCount(0);
    expect(await page.evaluate(() => location.hash)).toBe("");
    if (via === "github") expect(await page.evaluate(() => location.search)).toMatch(/^\?signup\b/);
    // Put away, it's gone.
    await page.locator("[data-added-note-dismiss]").click();
    await expect(page.locator("[data-added-note]")).toHaveCount(0);
  });
}

// Arugula #2449: First run v2's sign-in, opened by the desktop app on the
// machine's join link with its ticket and nonce (`&app=TICKET.NONCE`).
// Signed out, the page goes straight to GitHub with the ticket and nonce
// for control to check. Back from it, control says (`auto`) this session
// signed in for that ticket and that join, so the machine is added with no
// dialog and the ticket is allowed with no prompt, to the app's loopback
// port. Control and GitHub are faked: GitHub's round trip lands on `next`.
// Whatever control doesn't vouch for asks: a browser signed in already,
// whose one sign-in for the ticket a control from before doesn't mark, and
// the ticket's page with no nonce.
const TICKET = "0123456789abcdef0123456789abcdef";
const NONCE = "ab".repeat(32);

async function appSignIn(page: import("@playwright/test").Page, o: { signedIn: boolean; marks: boolean }) {
  const seen = { added: [] as unknown[], allowed: 0, github: [] as URLSearchParams[], loopback: [] as string[] };
  let signedIn = o.signedIn;
  let bound = false;
  const { c: joining, code } = await waiting("daemon", "new-box");
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
  await page.route(/\/auth\/github\?/, (r) => {
    const q = new URL(r.request().url()).searchParams;
    seen.github.push(q);
    signedIn = true;
    // Control checks the nonce against the ticket; one from before ignores it.
    bound = o.marks && q.get("app") === TICKET && q.get("nonce") === NONCE;
    return r.fulfill({ status: 302, headers: { location: q.get("next") ?? "/" } });
  });
  await page.route(/^http:\/\/127\.0\.0\.1:59999\//, (r) => {
    seen.loopback.push(r.request().url());
    return r.fulfill({ body: "caught" });
  });
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    const method = r.request().method();
    if (url.pathname === "/api/me")
      return signedIn ? r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } }) : r.fulfill({ status: 401, json: { error: "signed out" } });
    if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [] } });
    if (url.pathname === "/api/teams") return r.fulfill({ json: { teams: [] } });
    if (url.pathname === `/api/joins/${code}` && method === "GET")
      return r.fulfill({ json: { code, cert: joining, urls: [], created: Date.now(), team: null, features: "presigned-invites,owner-moves,join-secret,owner-passkeys" } });
    if (url.pathname === `/api/joins/${code}/approve` && method === "POST") {
      seen.added.push(r.request().postDataJSON());
      return r.fulfill({ json: { approved: true, daemon: joining.device } });
    }
    if (url.pathname === `/api/app-login/${TICKET}` && method === "GET") {
      const said = { name: "Arugula app on test-mac", allowed: false, kind: "app", from: "127.0.0.1", same_network: true };
      return r.fulfill({ json: o.marks ? { ...said, auto: bound, join: code } : said });
    }
    if (url.pathname === `/api/app-login/${TICKET}/allow` && method === "POST") {
      seen.allowed++;
      return r.fulfill({ json: { redirect: `http://127.0.0.1:59999/arugula-signin?ticket=${TICKET}&grant=ab12` } });
    }
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });
  return { seen, code, joining };
}

test("First run v2's sign-in: GitHub at once with the app's nonce, then the machine added and the ticket allowed on control's word", async ({ page }) => {
  const { seen, code, joining } = await appSignIn(page, { signedIn: false, marks: true });
  await page.goto(`${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS&app=${TICKET}.${NONCE}`);
  await expect.poll(() => seen.loopback.length, { timeout: 15_000 }).toBe(1);
  expect(seen.github.map((q) => [q.get("reauth"), q.get("app"), q.get("nonce"), q.get("next")])).toEqual([
    ["true", TICKET, NONCE, `/#join=${code}&app=${TICKET}.${NONCE}`],
  ]);
  // The join's secret never went to control (#760).
  expect(seen.github[0].toString()).not.toContain("ABCD-EFGH-JKMN-PQRS");
  expect(seen.added).toEqual([{ team: null, mac: await oneClickMac("ABCD-EFGH-JKMN-PQRS", "a1", joining) }]);
  expect(seen.allowed).toBe(1);
  expect(seen.loopback).toEqual([`http://127.0.0.1:59999/arugula-signin?ticket=${TICKET}&grant=ab12`]);
});

test("the same link in a browser signed in already, with no word from control, still asks Add and then Allow", async ({ page }) => {
  const { seen, code } = await appSignIn(page, { signedIn: true, marks: false });
  await page.goto(`${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS&app=${TICKET}.${NONCE}`);
  // It signs in for the ticket once, which this control doesn't mark: so it asks.
  const dialog = page.getByRole("dialog", { name: "Add a machine?" });
  await expect(dialog.locator("[data-approve-join]")).toBeVisible({ timeout: 15_000 });
  expect(seen.github).toHaveLength(1);
  expect(seen.added).toEqual([]);
  await dialog.locator("[data-approve-join]").click();
  await expect(page.locator("[data-app-login-allow]")).toBeVisible();
  await page.waitForTimeout(500);
  expect(seen.allowed).toBe(0);
  expect(seen.loopback).toEqual([]);
});

test("the app's ticket with no nonce asks for Allow, in the app's window too", async ({ page }) => {
  const { seen } = await appSignIn(page, { signedIn: true, marks: true });
  await page.addInitScript(() => Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", firstRunV2: true } }));
  await page.goto(`${origin}/#app=${TICKET}`);
  await expect(page.locator("[data-app-login-allow]")).toBeVisible();
  await page.waitForTimeout(500);
  expect(seen.allowed).toBe(0);
  expect(seen.github).toEqual([]);
});

// #997: no browser becomes a device any more where control signs tokens:
// not the account's first (which used to sign itself as its root), and not
// the desktop app's window. Each lists its machines from the directory and
// asks control for tokens, with no `/api/devices` POST.
for (const app of [false, true]) {
  test(`the account's first ${app ? "app window" : "browser"} takes tokens and never enrolls`, async ({ page }) => {
    const enrolled: string[] = [];
    if (app) await page.addInitScript(() => Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac" } }));
    await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
    await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
    await page.route(/\/api\//, async (r) => {
      const url = new URL(r.request().url());
      const method = r.request().method();
      // No device yet: no root.
      if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: null, passkeys: 0 } });
      if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [{ id: machine.id, name: "box", urls: [origin], online: true, last_seen: null, noise: machine.noise }] } });
      if (url.pathname === `/api/machines/${machine.id}/token` && method === "POST") return r.fulfill({ json: { token: token(), expires: Math.floor(Date.now() / 1000) + 300, role: "owner" } });
      if (url.pathname.startsWith("/api/devices") && method === "POST") enrolled.push(url.pathname);
      return r.fulfill({ status: 404, json: { error: "not here" } });
    });

    await page.goto(`${origin}/`);
    await expect.poll(() => page.evaluate(() => window.__arugula?.control?.phase)).toBe("ready");
    await expect.poll(() => page.evaluate((id) => window.__arugula.client.e2e?.daemon.id === id && window.__arugula.client.connected, machine.id), { timeout: 20_000 }).toBe(true);
    expect(enrolled).toEqual([]);
  });
}

// #997, #1004, #1007: an older CLI's join asks to be one of the account's
// devices, which nothing approves now: the page says how to sign the CLI
// in from a browser instead, and turning it down ends the CLI's wait.
test("a CLI's device join isn't approved, and points it at arugula login --browser", async ({ page }) => {
  const { c: cli, code } = await waiting("cli", "Arugula CLI on laptop");
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } });
    if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [] } });
    if (url.pathname === `/api/joins/${code}`) return r.fulfill({ json: { code, cert: cli, urls: [], created: Date.now(), team: null, features: "join-secret" } });
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });
  await page.goto(`${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS`);
  const dialog = page.getByRole("dialog", { name: "Sign in the command line?" });
  await expect(dialog.locator("[data-join-cli-browser]")).toContainText("laptop");
  await expect(dialog.locator("[data-join-cli-command]")).toContainText(`arugula login --browser ${origin}`);
  await expect(dialog.locator("[data-approve-join]")).toHaveCount(0);
  await expect(dialog.getByRole("button", { name: "Turn it down" })).toBeVisible();
});

// aru-131, #1007: an older phone app's join the same way: it's told to
// update and sign in there, and turning it down ends its wait.
test("a phone app's device join isn't approved, and says to update the app", async ({ page }) => {
  const { c: app, code } = await waiting("browser", "Arugula on iPhone");
  const rejected: unknown[] = [];
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } });
    if (url.pathname === "/api/directory") return r.fulfill({ json: { daemons: [] } });
    if (url.pathname === `/api/joins/${code}`) return r.fulfill({ json: { code, cert: app, urls: [], created: Date.now(), team: null, features: "join-secret" } });
    if (url.pathname === `/api/joins/${code}/reject`) {
      rejected.push(r.request().postDataJSON());
      return r.fulfill({ json: {} });
    }
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });
  await page.goto(`${origin}/#join=${code}.ABCD-EFGH-JKMN-PQRS`);
  const dialog = page.getByRole("dialog", { name: "Sign in the Arugula app?" });
  await expect(dialog.locator("[data-join-app-update]")).toHaveText(
    "Arugula on iPhone asks to be one of your devices. This needs a newer Arugula app: update it on the phone, then sign in there.",
  );
  await expect(dialog.locator("[data-approve-join]")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Turn it down" }).click();
  await expect(dialog).toBeHidden();
  // It names no device: this browser has none.
  await expect.poll(() => rejected).toEqual([{}]);
});

// Arugula #960: a panel opened right after signing in, while the page is
// still switching to the machine, stays open: the overlay mounts again on
// the switch (`ControlRoot` is keyed by the client's base), and the open
// panel is held above it. The directory waits until the panel is open, so
// the switch comes after it.
test("a panel opened right after signing in is still open once the machine is connected", async ({ page }) => {
  let release = () => {};
  const listed = new Promise<void>((r) => (release = r));
  await page.route(/\/control\.json$/, (r) => r.fulfill({ json: { control: true, url: origin, github: true, passkeys: false, vapid: "" } }));
  await page.route(/\/\.well-known\/jwks\.json$/, (r) => r.fulfill({ json: jwks() }));
  await page.route(/\/api\//, async (r) => {
    const url = new URL(r.request().url());
    const method = r.request().method();
    if (url.pathname === "/api/me") return r.fulfill({ json: { account: "a1", login: "me", name: "Me", root: rootDevice, passkeys: 0 } });
    if (url.pathname === "/api/directory") {
      await listed;
      return r.fulfill({ json: { daemons: [{ id: machine.id, name: "box", urls: [origin], online: true, last_seen: null, noise: machine.noise }] } });
    }
    if (url.pathname === `/api/machines/${machine.id}/token` && method === "POST") return r.fulfill({ json: { token: token(), expires: Math.floor(Date.now() / 1000) + 300, role: "owner" } });
    return r.fulfill({ status: 404, json: { error: "not here" } });
  });

  await page.goto(`${origin}/`);
  await controlPanel(page, "account");
  const before = await page.evaluate(() => window.__arugula.client.base);
  release();
  await expect.poll(() => page.evaluate((id) => window.__arugula.client.e2e?.daemon.id === id && window.__arugula.client.connected, machine.id), { timeout: 20_000 }).toBe(true);
  // The page did switch, so the overlay mounted again.
  expect(await page.evaluate(() => window.__arugula.client.base)).not.toBe(before);
  await expect(page.getByRole("dialog").getByRole("heading", { name: "Sign-in and account" })).toBeVisible();
});
