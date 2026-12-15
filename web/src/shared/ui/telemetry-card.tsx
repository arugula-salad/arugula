import { CloseIcon, IconButton } from "./icons";
import { useSubscribe } from "./hooks";
import { dialogUp, subscribeDialogs } from "./modal";
// The question about usage counts (the telemetry track): a card among the
// notes above the panes, not a dialog (#690), so nothing waits on it: no
// backdrop, no focus trap, and it covers no pane (Arugula #2157). Its title and footer are the
// dialogs' (15/600; buttons.css order, Cancel first). Control's page asks for the
// account (M104, ./account-telemetry.tsx); the machine's web client
// asks for the machine (M103, shell/ui/machine-telemetry.tsx), with its own
// words and the machine's preview under *What's sent*. Closing it without
// answering asks again on the next load. While a dialog is up (Getting
// started's greeting on a first visit) it waits, so one panel shows at a
// time, as modal.tsx's dialogUp says (Arugula #280).

export function TelemetryCard({
  about,
  preview,
  answer,
  later,
}: {
  /** What would be sent, and what never is. */
  about: string;
  /** The next report as it would go (`telemetry.get`'s preview), shown
   * under *What's sent*. */
  preview?: unknown;
  answer: (on: boolean) => void;
  later: () => void;
}) {
  useSubscribe(subscribeDialogs);
  if (dialogUp()) return null;
  return (
    <section class="telemetry-card" role="region" aria-label="Help improve Arugula?" data-telemetry-card>
      <IconButton label="Not now" class="modal-close" onClick={later}>
        <CloseIcon size="md" />
      </IconButton>
      <h2>Help improve Arugula?</h2>
      <p>{about}</p>
      {preview !== undefined && <TelemetryPreview preview={preview} />}
      <div class="prompt-buttons">
        <button class="secondary" data-telemetry-no onClick={() => answer(false)}>
          No thanks
        </button>
        <button class="primary" data-telemetry-yes onClick={() => answer(true)}>
          Yes, send them
        </button>
      </div>
    </section>
  );
}

/** *What's sent*: the report as JSON, folded away until asked for. */
export function TelemetryPreview({ preview }: { preview: unknown }) {
  return (
    <details class="telemetry-preview" data-telemetry-preview>
      <summary>What's sent</summary>
      <pre>{JSON.stringify(preview, null, 2)}</pre>
    </details>
  );
}
