// The fixture page for news (Arugula #1690): a state's mark and a count,
// from plain data, so news.spec.ts can turn the mark failing and the count
// up. `window.__fx.set({ state, n })` draws them again.

import { render } from "preact";
import "../src/shared/style.css";
import { apply as applyAppearance } from "../src/shared/appearance";
import { StateMark, type State } from "../src/shared/kit/state-mark";
import { Count } from "../src/shared/ui/state-chip";

applyAppearance();
const root = document.createElement("div");
document.body.append(root);
let now: { state: State; n: number } = { state: "working", n: 1 };
const draw = () =>
  render(
    <p>
      <StateMark state={now.state} /> <Count for="you">{now.n}</Count>
    </p>,
    root,
  );
draw();
(window as unknown as { __fx: unknown }).__fx = { set: (s: Partial<typeof now>) => ((now = { ...now, ...s }), draw()) };
