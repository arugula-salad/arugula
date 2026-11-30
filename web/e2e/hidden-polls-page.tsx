// The fixture page for polls that rest while the page is hidden (Arugula
// #1656): `?run=` names the one it runs, the real code each time, with
// every answer hidden-polls.spec.ts's. `app`: the app's machine list
// (AppSession, `/api/directory`). `presence`: chat's heartbeat. `control`:
// control's page (ControlSession, signed in with tokens). `hosted`: a
// cloud workspace's page, still being made. No daemon or control is
// involved.

import { render } from "preact";
import { AppSession } from "../src/app/session";
import { presence } from "../src/shared/chat/presence";
import { ControlSession } from "../src/shell/control";
import { HostedWorkspacePage } from "../src/platform/pages/hosted-workspace";

const run = new URLSearchParams(location.search).get("run");
if (run === "app") new AppSession(() => ({ account: "acc_me", login: "me" }), "https://control.example").start();
else if (run === "presence") presence.start();
else if (run === "control") void new ControlSession({ control: true, url: location.origin, github: false, passkeys: false, vapid: "" }).boot();
else if (run === "hosted") render(<HostedWorkspacePage project="prj_1" workspace="hw_1" />, document.getElementById("root")!);
