// The fixture page for chat's object cards (Arugula #1629): a message's
// previews from plain data, so the spec needs no daemon or control. The
// spec answers its `/api/chat/rooms/…/previews` read; ?theme=light paints
// Arugula light.
import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/kit/kit.css";
import { apply, setAppearance } from "../src/shared/appearance";
import { MessagePreviews, useLinked } from "../src/shared/chat/previews";

setAppearance({ theme: new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark" } as never);
apply();
document.documentElement.style.overflow = "auto";
document.body.style.overflow = "auto";

const TEXT = "https://github.com/arugula-salad/arugula/pull/3071 https://app.arugula.io/issues/iss_1 https://app.arugula.io/runs/run_1 https://app.arugula.io/deploys/dep_1";

function Cards() {
  const linked = useLinked("room_cards", 1, TEXT);
  return <MessagePreviews room="room_cards" seq={1} text={TEXT} mine={false} linked={linked} />;
}

render(
  <main style="padding:16px;width:480px;background:var(--canvas)" data-cards>
    <Cards />
  </main>,
  document.getElementById("root")!,
);
