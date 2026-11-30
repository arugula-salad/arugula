// The fixture page for a Doc's stat tiles (Arugula #1676): the Doc renderer
// alone, with one section holding the six tiles of the Doc in the issue's
// screenshot ("Per-hour estimate"), so the spec needs no daemon or control.
// The spec serves it at /doc-stats.html; ?n=3 draws the first three.
import { render } from "preact";
import "../src/shared/style.css";
import { apply, setAppearance } from "../src/shared/appearance";
import { DocBlock } from "../src/shared/docs/doc-render";
import { TILES } from "./doc-stats-cases";

setAppearance({ theme: "dark" } as never);
apply();

const body = ["**Scenario:** one visible app tab on the overview.", "", "```stats", JSON.stringify(TILES.slice(0, Number(new URLSearchParams(location.search).get("n") ?? TILES.length)), null, 2), "```"].join("\n");

render(
  <div style="display:flex;flex-direction:column;height:100vh">
    <DocBlock
      id={1}
      s={{ title: "Idle traffic", rev: 1, entries: [{ id: "s1", heading: "Per-hour estimate", intent: "", body, rev: 1 }] }}
      fresh={new Map()}
      load={async () => null}
    />
  </div>,
  document.getElementById("root")!,
);
