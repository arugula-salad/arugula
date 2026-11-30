// The fixture page for chat's object cards (Arugula #1629): a message's
// previews from plain data, so the spec needs no daemon or control. The
// spec answers its `/api/chat/rooms/…/previews` read; ?theme=light paints
// Arugula light.
import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/kit/kit.css";
import { apply, setAppearance } from "../src/shared/appearance";
import { MessagePreviews } from "../src/shared/chat/previews";

setAppearance({ theme: new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark" } as never);
apply();
document.documentElement.style.overflow = "auto";
document.body.style.overflow = "auto";

render(
  <main style="padding:16px;width:480px;background:var(--canvas)" data-cards>
    <MessagePreviews room="room_cards" seq={1} text="https://github.com/arugula-salad/arugula/pull/3071 https://app.arugula.io/issues/iss_1 https://app.arugula.io/runs/run_1 https://app.arugula.io/deploys/dep_1" mine={false} />
  </main>,
  document.getElementById("root")!,
);
