// An owner's voice calls (Arugula #1924, aru-146): whether its rooms have
// calls, whether they're transcribed, where the speech is turned into text,
// and how long what's said is kept (transcripts, summaries and guided
// sessions' logs; 90 days unless the owners change it, Arugula #2344). Four of the owner's settings
// (./calls-settings, `GET/PUT /api/owners/{owner}/settings` as Project
// defaults reads them), with no project layer; only its owners see and
// change them. Each change takes effect now, the selects' too: one PUT each.
//
// Shown only where the server knows the keys, so a page ahead of its server
// shows nothing. Speech to text is local, on a teammate's machine; the
// cloud is named, and can't be picked until there is one.

import { useEffect, useState } from "preact/hooks";
import { LoadFailed, Section } from "../../shared/ui/settings-section";
import { CALLS, STT, TRANSCRIPT_DAYS, TRANSCRIPTION, callsOf, callsSummary, keepChoices, keepNote, keepWords, type Calls } from "./calls-settings";
import type { EffectiveSetting } from "./overrides";
import { hubCall } from "./teams";

const enc = encodeURIComponent;

export function OwnerCalls({ owner, name, role }: { owner: string; name: string; role: string | undefined }) {
  const [c, setC] = useState<Calls | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [again, setAgain] = useState(0);
  const mine = role === "owner";
  const path = `/api/owners/${enc(owner)}/settings`;
  useEffect(() => {
    if (!mine) return;
    let live = true;
    hubCall<EffectiveSetting[]>("GET", path).then(
      (all) => {
        if (!live) return;
        setC(callsOf(all));
        setErr("");
      },
      (e: Error) => live && setErr(e.message),
    );
    return () => void (live = false);
  }, [path, mine, again]);
  if (!mine || c === null) return null;
  const put = async (key: string, value: unknown, next: Calls) => {
    setBusy(true);
    setErr("");
    try {
      await hubCall("PUT", path, { key, value });
      setC(next);
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const who = name || "the team";
  return (
    <Section
      id="calls"
      title="Calls"
      summary={c ? callsSummary(c) : err ? "Couldn't load" : undefined}
      lede={`Voice calls in ${who}'s channels, direct messages and threads, and what's kept of them.`}
      more={<p>A call's transcript is posted in its thread as it goes, and everyone on the call is told. Anyone on it can pause it. Audio is never kept. Its transcript and summary, and a guided session's log, are deleted once they're older than you keep them. A guided session's card keeps its own words.</p>}
      hooks={{ "data-owner-calls": owner }}
    >
      {c && (
        <>
          <label class="settings-switch">
            <input
              type="checkbox"
              role="switch"
              class="sw-switch"
              checked={c.calls}
              disabled={busy}
              aria-busy={busy || undefined}
              aria-label={`Calls for ${who}`}
              data-calls-on={owner}
              onChange={(e) => {
                const on = e.currentTarget.checked;
                void put(CALLS, on ? null : false, { ...c, calls: on });
              }}
            />
            <span>Calls, with the 📞 in its rooms. Off, nobody starts or joins one, and one going on isn't transcribed.</span>
          </label>
          {c.calls && (
            <label class="settings-switch">
              <input
                type="checkbox"
                role="switch"
                class="sw-switch"
                checked={c.transcription}
                disabled={busy}
                aria-busy={busy || undefined}
                aria-label={`Transcribe ${who}'s calls`}
                data-calls-transcription={owner}
                onChange={(e) => {
                  const on = e.currentTarget.checked;
                  void put(TRANSCRIPTION, on ? null : false, { ...c, transcription: on });
                }}
              />
              <span>Transcription, by a teammate's machine on the call. Off stops a call's transcript where it is.</span>
            </label>
          )}
          {c.calls && c.transcription && (
            <p class="settings-row">
              <label>
                Speech to text{" "}
                <select class="field" value={c.stt} disabled={busy} data-calls-stt={owner} onChange={(e) => void put(STT, e.currentTarget.value, { ...c, stt: e.currentTarget.value })}>
                  <option value="local">On a teammate's machine</option>
                  <option value="cloud" disabled>
                    In the cloud (not yet)
                  </option>
                </select>
              </label>
            </p>
          )}
          <p class="settings-row">
            <label>
              Keep transcripts, summaries and guided logs{" "}
              <select
                class="field"
                value={c.days === null ? "" : String(c.days)}
                disabled={busy}
                data-calls-keep={owner}
                onChange={(e) => {
                  const days = e.currentTarget.value ? Number(e.currentTarget.value) : null;
                  void put(TRANSCRIPT_DAYS, days, { ...c, days, daysSet: true });
                }}
              >
                {keepChoices(c.days).map((d) => (
                  <option key={String(d)} value={d === null ? "" : String(d)}>
                    {keepWords(d)}
                  </option>
                ))}
              </select>
            </label>{" "}
            {keepNote(c) && (
              <span class="dim" data-calls-keep-note={owner}>
                {keepNote(c)}
              </span>
            )}
          </p>
        </>
      )}
      {err ? c === undefined ? <LoadFailed err={err} retry={() => setAgain((n) => n + 1)} /> : <p class="control-error">{err}</p> : null}
    </Section>
  );
}
