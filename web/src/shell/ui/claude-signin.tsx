// Sign in with Claude on a cloud workspace (Arugula #2203): a person with
// only a browser puts their Claude plan behind the workspace's agents.
// The box runs `claude setup-token` (`claude_login.start`,
// crates/daemon/src/hosted/claude_login.rs) and answers its claude.ai
// link; the person signs in there in another tab and pastes back the code
// claude.ai shows; the box answers the token, and this sets it as the
// project's Anthropic key, as a pasted one is set (the platform's
// `PUT …/inference-keys/anthropic`, a project owner's). The token is never
// shown, and the box keeps nothing of it. Opened by the cloud workspace's
// page (`?signin` on its machine's address).

import { useEffect, useState } from "preact/hooks";
import type { Client } from "../client";
import { Modal } from "../../shared/ui/modal";
import { platformFetch } from "../../shared/maintenance";
import { OPS, opPath, type OpName } from "../ops";

let open: Client | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

/** Show Sign in with Claude for the cloud workspace `client` reaches. */
export function signInWithClaude(client: Client) {
  open = client;
  changed();
}

export function ClaudeSignInLayer() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const fn = () => setTick((t) => t + 1);
    listeners.add(fn);
    return () => {
      listeners.delete(fn);
    };
  }, []);
  if (!open) return null;
  return (
    <ClaudeSignIn
      client={open}
      close={() => {
        open = null;
        changed();
      }}
    />
  );
}

/** The daemon's answer, or its `{error}` thrown. */
async function ask<T>(client: Client, op: OpName, body?: unknown): Promise<T> {
  const r = await client.request(OPS[op].method, opPath(op), body);
  const v = await r.json<T & { error?: string }>().catch(() => null);
  // A hosted box's owners are the project's (authz's default for these routes).
  if (r.status === 403) throw new Error("Only an owner of the project signs its agents in.");
  if (!r.ok) throw new Error(v?.error ?? `The workspace said ${r.status}`);
  return v as T;
}

type Step = { at: "starting" } | { at: "code"; url: string } | { at: "saving" } | { at: "done" } | { at: "failed"; error: string };

function ClaudeSignIn({ client, close }: { client: Client; close: () => void }) {
  const project = client.e2e?.hosted?.project;
  const [step, setStep] = useState<Step>(project ? { at: "starting" } : { at: "failed", error: "Sign in with Claude is for a cloud workspace." });
  const [code, setCode] = useState("");
  const [err, setErr] = useState("");
  const start = () => {
    setStep({ at: "starting" });
    setErr("");
    ask<{ url: string }>(client, "claude_login.start", {}).then(
      (v) => setStep({ at: "code", url: v.url }),
      (e: Error) => setStep({ at: "failed", error: e.message }),
    );
  };
  useEffect(() => {
    if (project) start();
  }, []);
  const cancel = () => {
    if (step.at === "code") void client.request(OPS["claude_login.cancel"].method, opPath("claude_login.cancel")).catch(() => {});
    close();
  };
  const submit = async () => {
    if (step.at !== "code" || !project || !code.trim()) return;
    const url = step.url;
    setErr("");
    setStep({ at: "saving" });
    try {
      const { token } = await ask<{ token: string }>(client, "claude_login.finish", { code: code.trim() });
      const r = await platformFetch(`/api/projects/${encodeURIComponent(project)}/inference-keys/anthropic`, {
        method: "PUT",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ value: token }),
      });
      if (!r.ok) {
        const v = (await r.json().catch(() => ({}))) as { error?: string };
        throw new Error(v.error ?? `Couldn't keep it for the project (${r.status})`);
      }
      setCode("");
      setStep({ at: "done" });
    } catch (e) {
      // The box's login ends with its answer: a new code needs a new link.
      setErr((e as Error).message);
      setStep({ at: "code", url });
      start();
    }
  };
  const buttons =
    step.at === "done" ? (
      <button type="button" class="primary" onClick={close} data-claude-signin-close>
        Done
      </button>
    ) : (
      <>
        <button type="button" class="secondary" onClick={cancel}>
          Cancel
        </button>
        {step.at === "failed" ? (
          project && (
            <button type="button" class="primary" onClick={start}>
              Try again
            </button>
          )
        ) : (
          <button type="submit" class="primary" disabled={step.at !== "code" || !code.trim()} data-claude-signin-submit>
            {step.at === "saving" ? "Signing in…" : "Sign in"}
          </button>
        )}
      </>
    );
  return (
    <Modal
      title="Sign in with Claude"
      class="agent-dialog"
      close={cancel}
      root={{ "data-claude-signin": step.at }}
      buttons={buttons}
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      {step.at === "done" ? (
        <p data-claude-signin-done>Signed in. This project's cloud workspaces now run Claude on your plan, from each agent's next turn.</p>
      ) : (
        <div class="agent-body">
          <p class="dim">Its agents run on your Claude Pro or Max plan. Arugula never pays for them, and never sees your password.</p>
          {step.at === "starting" && <p class="dim">Asking the workspace for a sign-in link…</p>}
          {(step.at === "code" || step.at === "saving") && (
            <>
              <p>
                1.{" "}
                <a href={step.at === "code" ? step.url : undefined} target="_blank" rel="noopener noreferrer" data-claude-signin-link>
                  Open claude.ai and sign in
                </a>
                .
              </p>
              <label>
                2. Paste the code claude.ai shows you
                <input
                    type="password"
                    autocomplete="off"
                    autofocus
                    value={code}
                    disabled={step.at === "saving"}
                    data-claude-signin-code
                    onInput={(e) => setCode(e.currentTarget.value)}
                />
              </label>
            </>
          )}
          {step.at === "failed" && (
            <p class="control-error" role="alert" data-claude-signin-error>
              {step.error}
            </p>
          )}
          {err && (
            <p class="control-error" role="alert" data-claude-signin-error>
              {err}
            </p>
          )}
        </div>
      )}
    </Modal>
  );
}
