// The fixture page for a Doc's page on a phone (Arugula #1548): the app's
// own pages (the platform's router, rail and pages) with the app's agent
// panel, as a Doc an agent wrote has it, and every platform answer the
// spec's (doc-phone.spec.ts routes them). No machine is reached: the panel
// stays folded. Built with Vite and served at /p/… by the spec.

import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/frame.css";
import "../src/platform/platform.css";
import "../src/shared/fields.css";
import "../src/shared/buttons.css";
import { PlatformApiContext } from "../src/shared/platform-api";
import { MenuLayer, PromptLayer } from "../src/shared/ui/menu";
import { platformApi } from "../src/platform/api";
import { PlatformPage } from "../src/platform/page";
import { appAgentPanel } from "../src/app/machines";
import { localBackend, setSeenBackend } from "../src/shared/seen";
import { watchKeyboard } from "../src/shared/ui/keyboard";
import { apply } from "../src/shared/appearance";

setSeenBackend(localBackend());
watchKeyboard();
// The look the spec stored (doc-title-size.spec.ts's light), as the app puts it on.
apply();

const root = document.getElementById("root")!;
root.classList.add("frame");
render(
  <PlatformApiContext.Provider value={{ ...platformApi, AgentPanel: appAgentPanel(() => null) }}>
    <PlatformPage />
    <MenuLayer />
    <PromptLayer />
  </PlatformApiContext.Provider>,
  root,
);
