// The fixture page for chat's Doc and board chips (Arugula #1749): messages
// drawn as a room draws them, their text with its chips and its cards under
// it, from plain data. The spec answers its `/api/chat/rooms/…/previews`
// read; ?theme=light paints Arugula light.
import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/kit/kit.css";
import { apply, setAppearance } from "../src/shared/appearance";
import { ChatMarkdown } from "../src/shared/chat/chat-markdown";
import { MessagePreviews, unsaid, useChips, useLinked } from "../src/shared/chat/previews";

setAppearance({ theme: new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark" } as never);
apply();
document.documentElement.style.overflow = "auto";
document.body.style.overflow = "auto";

const DOC = "pdc_5e6462e79e533c63e3fec028408b9409";
const BOARD = "brd_d7347ed60e3b735391e8ce076e807e06";
const HIDDEN = "pdc_00000000000000000000000000000001";
const MESSAGES = [
  `the plan is in https://app.arugula.io/p/prj_3e5d802cb4b08d43/docs/${DOC}-design-pass#k=a-key_.`,
  `queued on https://app.arugula.io/boards/${BOARD}`,
  `see ${DOC} and ${BOARD}, not \`${BOARD}\``,
  `and https://app.arugula.io/p/prj_9/docs/${HIDDEN} or ${HIDDEN}`,
  `again https://app.arugula.io/boards/${BOARD}`,
  `notes: Design pass: v7 (${DOC}), and Old name (${DOC})`,
];

function Message({ seq, text }: { seq: number; text: string }) {
  const linked = useLinked("room_chips", seq, text);
  const chip = useChips(linked.chips);
  return (
    <div class="thread-msg" data-seq={seq}>
      <div class="msg-gutter" />
      <div class="msg-body">
        <ChatMarkdown text={unsaid(text, linked.chips)} chip={chip} />
        <MessagePreviews room="room_chips" seq={seq} text={text} mine={false} linked={linked} />
      </div>
    </div>
  );
}

render(
  <main style="padding:16px;width:480px;background:var(--canvas)" data-chips>
    {MESSAGES.map((text, i) => (
      <Message key={i} seq={i + 1} text={text} />
    ))}
  </main>,
  document.getElementById("root")!,
);
