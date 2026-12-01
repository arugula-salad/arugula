// A chat message's Markdown (#109, #105): the shared renderer with what only
// chat loads, the emoji table (when a message has a shortcode) and code
// blocks with colours and a copy button. Kept out of ui/markdown, which a
// Doc's share page bundles.

import { useMemo } from "preact/hooks";
import { CodeBlock } from "../ui/codeblock";
import { Markdown, type ChatKit } from "../ui/markdown";
import type { ForgeInline, IsMe } from "../ui/markup";
import { SHORTCODE, onlyEmoji, useEmoji, withEmoji } from "./emoji";

export function ChatMarkdown({
  text,
  isMe,
  landed,
  machine,
  tag,
  chip,
}: {
  text: string;
  isMe?: IsMe;
  landed?: (token: string) => boolean;
  machine?: ForgeInline["machine"];
  /** In an agents' room: its tags, as pills (Arugula #1522). */
  tag?: ForgeInline["tag"];
  /** A Doc's or a board's link or id, as its chip (Arugula #1749). */
  chip?: ForgeInline["chip"];
}) {
  // The shortcode table comes only for a text that has one.
  const table = useEmoji(SHORTCODE.test(text));
  const kit = useMemo<ChatKit>(
    () => ({ text: table ? (s) => withEmoji(s, table) : undefined, jumbo: onlyEmoji(text, table), Code: CodeBlock }),
    [text, table],
  );
  return <Markdown text={text} refs={null} chat={kit} isMe={isMe} landed={landed} machine={machine} tag={tag} chip={chip} />;
}
