// New, a phone's ＋ (navigation option B, Arugula #1813; iPhone's New.swift):
// a sheet with two things to start. Tell a board: pick one of the
// project's open boards (those with a lead first) and its channel opens
// with its box to write in; a post there reaches its lead. New idea: what
// you say is filed as an "Idea: …" issue, with what its agent is asked to
// do, and Arugula cloud's agent takes it; its thread opens, where the
// agent asks a question or two and posts the Doc it writes. Where cloud
// can't take it (its thread says why), the sheet asks "Run it on one of
// your machines?" (Arugula #1818, iPhone's `onMachine`): picked, it starts
// a Claude Code agent block there on the idea's issue, whose thread is the
// conversation, and that thread opens. A page that doesn't reach machines
// opens the thread as before. The kit's Sheet: Back closes it.

import { useEffect, useState } from "preact/hooks";
import type { NativeIssue, ProjectBoard } from "../shared/proto";
import { boards } from "../shared/boards/store";
import { chat } from "../shared/chat-store";
import { openOnChannel } from "../shared/boards/phone-channel";
import { issues } from "../shared/issues/store";
import { Button } from "../shared/kit/button";
import { TextField } from "../shared/kit/field";
import { Row } from "../shared/kit/row";
import { Sheet } from "../shared/kit/sheet";
import { usePlatformApi, type MachinePanes, type PlatformApi } from "../shared/platform-api";
import { useSubscribe } from "../shared/ui/hooks";
import { names, roomPath } from "./links";
import { go, pathOf } from "./router";
import { session } from "./session";

/** What a New idea's agent is asked to do, before your words (iPhone's `ideaInstructions`). */
export function ideaInstructions(name: string): string {
  return `A new idea from ${name}, on their phone. Their words are below.

If their words are only a title (one short line, not a sentence), first ask here, in this thread, what the idea is about: what it would do, and for whom. Write no Doc until they answer. Otherwise, ask at most two short questions here, in this thread, if you need to. Then write a project Doc that sets the idea out, in this project, with a prototype section when one fits, and post its link here. On Arugula's hosted box the tool is \`create_session_doc\` (then \`fill_session_doc\` for a section you left to fill later); in an agent block on one of their machines it's the arugula \`doc\` tool (kind \`new\` for its outline, then \`fill\` for each section). When ${name} asks for a board: in an agent block, make it with \`board_write\` (kind \`create_board\`, the Doc's rows as its items, then \`link_doc\`); on the hosted box you have no board tool, so tell them: "I can't make boards from here. Your chief of staff can: ask them to turn this Doc into a board."`;
}

/** An idea's title: its first line, cut short. */
export function ideaTitle(words: string): string {
  const t = (words.split("\n")[0] ?? words).trim();
  return `Idea: ${t.length > 70 ? `${t.slice(0, 69)}…` : t}`;
}

export function NewSheet({ project, close }: { project: string; close: () => void }) {
  const api = usePlatformApi();
  const [step, setStep] = useState<"choose" | "board" | "idea">("choose");
  const [list, setList] = useState<ProjectBoard[] | null>(null);
  const [words, setWords] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // The idea's issue, when cloud didn't take it: it runs on a machine instead.
  const [unhosted, setUnhosted] = useState<NativeIssue | null>(null);
  // Why the machine picked didn't start it.
  const [failed, setFailed] = useState<string | null>(null);
  const mp = api.machinePanes;
  useEffect(() => {
    if (step !== "board" || list) return;
    boards.list(project).then(
      (l) => setList(l.boards.filter((b) => !b.closed_at).sort((a, b) => Number(!!b.lead) - Number(!!a.lead))),
      (e: Error) => setProblem(e.message),
    );
  }, [step]);

  const tell = (b: ProjectBoard) => {
    openOnChannel(b.id, true);
    close();
    go(pathOf({ page: "board", project, board: b.id }, names));
  };
  const start = async () => {
    const text = words.trim();
    if (!text || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      const me = session.me?.name || session.me?.login || "the person";
      const made = await issues.create(project, { title: ideaTitle(text), body: `${ideaInstructions(me)}\n\n---\n\n${text}`, labels: [], assignees: [] });
      let a;
      try {
        a = await issues.agent(made.id);
      } catch (e) {
        if (!mp?.newAgent) throw e;
        setProblem((e as Error).message);
        setUnhosted(made);
        setBusy(false);
        return;
      }
      if (!a.session && mp?.newAgent) {
        // The thread says why (no box, no repo): try a machine.
        setUnhosted(made);
        setBusy(false);
        return;
      }
      close();
      api.toast(a.session ? `Started: ${made.title}` : `Filed ${made.title}; its thread says why no agent took it`);
      go(roomPath(a.room, undefined, a.seq));
    } catch (e) {
      setProblem((e as Error).message);
      setBusy(false);
    }
  };
  /** The idea as an agent block on machine `m`, working on its issue; its conversation is the issue's thread. */
  const onMachine = async (issue: NativeIssue, m: MachinePanes) => {
    if (busy) return;
    setBusy(true);
    setFailed(null);
    try {
      const prompt = `${issue.body}\n\nThis is Arugula issue #${issue.number} (${issue.id}) in project ${project}. Talk with them in its thread (post_thread with room ${issue.id}, and read_thread there for their answers). You're an agent block on ${m.name}, so the Doc is the arugula \`doc\` tool's: kind \`new\`, then \`fill\`.`;
      await mp!.newAgent!(m.machine, { prompt, title: issue.title, work: { issue: `#${issue.number}`, project } });
      const room = await chat.openObject(issue.id);
      close();
      api.toast(`Started on ${m.name}: ${issue.title}`);
      go(roomPath(room.id));
    } catch (e) {
      setFailed((e as Error).message);
      setBusy(false);
    }
  };

  const title = step === "choose" ? "New" : step === "board" ? "Tell a board" : "New idea";
  return (
    <Sheet title={title} onClose={close}>
      <div data-new-sheet={step}>
        {step === "choose" && (
          <>
            {/* Kept from the sheet's backdrop: the step drawn in its place would read as a tap outside. */}
            <Row title="Tell a board" meta={["Posts to its lead"]} onClick={(e) => (e.stopPropagation(), setStep("board"))} data-new-board="" />
            <Row title="New idea" meta={["Writes a Doc"]} onClick={(e) => (e.stopPropagation(), setStep("idea"))} data-new-idea="" />
          </>
        )}
        {step === "board" &&
          (list === null ? (
            <p class="m-meta">{problem ? `Couldn't read the boards: ${problem}` : "Reading the boards…"}</p>
          ) : list.length === 0 ? (
            <p class="m-meta">No open boards</p>
          ) : (
            list.map((b) => <Row key={b.id} title={b.title} meta={[b.lead ? `led by ${b.lead.session}` : "no lead"]} onClick={() => tell(b)} data-new-tell={b.id} />)
          ))}
        {step === "idea" && unhosted && (
          <>
            <p class="m-meta">{`Arugula cloud can't run it for you${problem ? `: ${problem}` : ""}. Run it on one of your machines?`}</p>
            <Machines machines={mp!} issue={unhosted} pick={(m) => void onMachine(unhosted, m)} />
            {failed && (
              <p class="m-meta" role="alert">
                {failed}
              </p>
            )}
          </>
        )}
        {step === "idea" && !unhosted && (
          <>
            <TextField label="Your idea" lines={4} placeholder="Say it however it comes out…" value={words} onInput={setWords} autoFocus data-new-idea-words="" />
            {problem && <p class="m-meta" role="alert">{problem}</p>}
            <Button kind="primary" disabled={!words.trim() || busy} onClick={() => void start()} data-new-idea-start="">
              {busy ? "Starting…" : "Start"}
            </Button>
          </>
        )}
      </div>
    </Sheet>
  );
}

/** Your online machines to run an idea on, as they come and go; or that none is. */
function Machines({ machines, issue, pick }: { machines: NonNullable<PlatformApi["machinePanes"]>; issue: NativeIssue; pick: (m: MachinePanes) => void }) {
  useSubscribe(machines.watch);
  const online = machines.list();
  if (online.length === 0)
    return (
      <p class="m-meta" data-new-idea-none="">
        No machine is online
      </p>
    );
  return <>{online.map((m) => <Row key={m.machine} title={m.name} meta={["Agent block", `#${issue.number}`]} onClick={() => pick(m)} data-new-idea-on={m.machine} />)}</>;
}
