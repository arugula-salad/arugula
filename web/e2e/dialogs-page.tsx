// The fixture page for the dialog and the side sheet (#690): a Modal, a
// ConfirmRemove, a SideSheet and the kit's Sheet (Look's) over a page with a field that listens for
// Escape the way a terminal pane does, so the spec can tell that Escape
// closed the dialog and went no further. dialogs.spec.ts builds this with
// Vite and serves it, so no daemon is involved.

import { render } from "preact";
import { useState } from "preact/hooks";
import "../src/shared/style.css";
import "../src/shared/fields.css";
import "../src/shared/buttons.css";
import "../src/shell/interaction-chrome.css";
import { Modal } from "../src/shared/ui/modal";
import { ConfirmRemove } from "../src/shared/ui/confirm";
import { SideSheet } from "../src/shared/ui/side-sheet";
import { Sheet } from "../src/shared/kit/sheet";

function Page() {
  const [open, setOpen] = useState<"modal" | "confirm" | "sheet" | "attention" | "palette" | "look" | null>(null);
  const close = () => setOpen(null);
  return (
    <main style="padding:24px">
      <button type="button" class="secondary" data-open="modal" onClick={() => setOpen("modal")}>
        Open dialog
      </button>
      <button type="button" class="secondary" data-open="confirm" onClick={() => setOpen("confirm")}>
        Open confirm
      </button>
      <button type="button" class="secondary" data-open="sheet" onClick={() => setOpen("sheet")}>
        Open sheet
      </button>
      <button type="button" class="secondary" data-open="attention" onClick={() => setOpen("attention")}>
        Open attention
      </button>
      <button type="button" class="secondary" data-open="palette" onClick={() => setOpen("palette")}>
        Open palette
      </button>
      <button type="button" class="secondary" data-open="look" onClick={() => setOpen("look")}>
        Open look
      </button>
      <p>
        <input data-pane-field aria-label="A pane's field" />
      </p>
      {open === "modal" && (
        <Modal
          title="Rename the pane"
          close={close}
          buttons={
            <>
              <button type="button" class="secondary" onClick={close}>
                Cancel
              </button>
              <button type="button" class="primary" data-ok onClick={close}>
                Rename
              </button>
            </>
          }
        >
          <input aria-label="Name" data-autofocus />
          <input type="range" aria-label="Size" data-slider min="0" max="100" value="50" />
        </Modal>
      )}
      {open === "confirm" && (
        <ConfirmRemove title="Close this pane?" go={close} cancel={close}>
          <p>What runs in it stops.</p>
        </ConfirmRemove>
      )}
      {open === "palette" && (
        // The pickers' shape (shell/ui/picker.tsx): a Modal without its card,
        // a search field over a list.
        <Modal bare close={close} label="Directory picker" class={matchMedia("(max-width: 600px)").matches ? "picker phone" : "picker"}>
          <input class="picker-filter" role="combobox" aria-expanded="true" aria-label="Directory" aria-controls="fixture-results" placeholder="Type a directory" data-palette-input data-autofocus />
          <ul id="fixture-results" class="picker-list" role="listbox" aria-label="Directories">
            <li class="picker-row selected" role="option" aria-selected="true">
              <span class="picker-label">New tab</span>
            </li>
            <li class="picker-row" role="option">
              <span class="picker-label">Split pane</span>
            </li>
          </ul>
        </Modal>
      )}
      {open === "look" && (
        // Look's shape (shell/ui/appearance.tsx): the kit's Sheet with sliders in it.
        <Sheet title="Look" onClose={close}>
          <input type="range" aria-label="Text size" data-slider min="0" max="100" value="50" />
        </Sheet>
      )}
      {open === "sheet" && (
        <SideSheet title="A row with a long title that wraps over more than one line" close={close} root={{ "data-sheet": true }}>
          <a href="#one">One</a> <button type="button">Two</button> <input aria-label="Three" />
        </SideSheet>
      )}
      {open === "attention" && (
        <SideSheet
          class="ws-att"
          title="Needs you"
          subtitle="nothing waiting"
          close={close}
          root={{ "data-attention-drawer": true }}
          foot={
            <>
              <span>Looking here answers nothing.</span>
              <button type="button" class="link">
                Notifications…
              </button>
            </>
          }
        >
          <div class="ws-att-list" role="listbox" aria-label="What needs you" tabIndex={-1} />
        </SideSheet>
      )}
    </main>
  );
}

// What reaches the page after the dialog's own handlers: Escape, as a pane's terminal would hear it.
(window as unknown as { escapes: number }).escapes = 0;
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") (window as unknown as { escapes: number }).escapes++;
});

render(<Page />, document.getElementById("root")!);
