// Arugula's icons, all of them, in one file (#691): plain strokes in the
// text's color on a 24 grid, so every palette draws them. Each sits beside a
// label or carries the button's aria-label; none is the only sign of
// anything. `Svg` is the one wrapper: it sets the stroke (1.7, or 2 at `xs`,
// so a 12px icon still draws about 1px) and the size, which is a name
// (`xs` 12, `sm` 14, `md` 16, `lg` 18: `--icon-*` in style.css) or, until
// the callers move to the names, a number.
//
// The chevrons, check, close, expand, external link, command, copy, pencil,
// star, reload, back arrow, trash, arrows, phone, microphone and lock are Lucide's paths
// (https://lucide.dev, ISC licence; some derive from Feather, MIT; both
// notices are in THIRD_PARTY.md), copied in and drawn at this file's stroke.

import type { ComponentChildren, JSX } from "preact";
import type { KindGlyph } from "../kinds";

export type IconSize = "xs" | "sm" | "md" | "lg";
const PX: Record<IconSize, number> = { xs: 12, sm: 14, md: 16, lg: 18 };

export const Svg = ({ children, size = "lg", class: extra, ...rest }: { children?: ComponentChildren; size?: IconSize; class?: string } & Omit<JSX.IntrinsicElements["svg"], "size" | "class" | "children" | "width" | "height">) => {
  const px = PX[size];
  const named = ` icon-${size}`;
  return (
    <svg
      class={`icon${named}${extra ? ` ${extra}` : ""}`}
      width={px}
      height={px}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width={size === "xs" ? 2 : 1.7}
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      {...rest}
    >
      {children}
    </svg>
  );
};

type Sized = { size?: IconSize };

/** Arugula's own mark (public/icon.svg): a prompt and a cursor. */
export const Mark = () => (
  <svg class="icon mark" width="22" height="22" viewBox="0 0 64 64" aria-hidden="true">
    <rect width="64" height="64" rx="14" fill="var(--card-raised)" />
    <path d="M16 22l12 10-12 10" fill="none" stroke="var(--accent)" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" />
    <path d="M33 44h15" stroke="var(--ink)" stroke-width="5" stroke-linecap="round" />
  </svg>
);

// The rail's (M108, #376; the platform page's rail too). A place's icon has
// one `.d` sub-path, which the rail fills 35% in the place's hue (Joy, #1679).

export const SessionsIcon = () => (
  <Svg>
    <rect x="3.5" y="4.5" width="17" height="15" rx="2" />
    <path d="M9 4.5v15M5.5 8.5h1.5M5.5 11.5h1.5" />
  </Svg>
);

export const PanesIcon = ({ size = "lg" }: Sized) => (
  <Svg size={size}>
    <rect x="3.5" y="4.5" width="17" height="15" rx="2" />
    <path d="M12 4.5v15M12 12h8.5" />
  </Svg>
);

export const SwarmIcon = () => (
  <Svg>
    <circle cx="6" cy="7" r="2" />
    <circle cx="18" cy="6" r="2" />
    <circle cx="12" cy="13" r="2" />
    <circle cx="6" cy="18.5" r="2" />
    <circle cx="18" cy="18" r="2" />
    <path d="M7.6 8.3l2.8 3.3M16.4 7.3l-2.9 4.2M10.5 14.3l-3 2.9M13.6 14.2l3 2.6" />
  </Svg>
);

export const BoardsIcon = ({ size = "lg" }: Sized = {}) => (
  <Svg size={size}>
    <rect class="d" x="3.5" y="4.5" width="17" height="15" rx="2" />
    <path d="M8 8v3M12 8v6M16 8v4" />
  </Svg>
);

export const ChatIcon = ({ size = "lg" }: Sized = {}) => (
  <Svg size={size}>
    <path class="d" d="M4.5 6.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H10l-4 3.5v-3.5h0.5a2 2 0 0 1-2-2z" />
  </Svg>
);

export const AgentsIcon = ({ size = "lg" }: Sized = {}) => (
  <Svg size={size}>
    <rect x="5" y="8" width="14" height="11" rx="3" />
    <path d="M12 8V4.5M10 4.5h4" />
    <circle cx="9.5" cy="13.5" r="1" />
    <circle cx="14.5" cy="13.5" r="1" />
  </Svg>
);

/** A project's deploys (Arugula #989's rail): up, and out. */
export const DeploysIcon = () => (
  <Svg>
    <path d="M12 4v11M7.5 8.5L12 4l4.5 4.5M5 19.5h14" />
  </Svg>
);

export const DocsIcon = ({ size = "lg" }: Sized = {}) => (
  <Svg size={size}>
    <path class="d" d="M7 4h7l4 4v12H7z" />
    <path d="M14 4v4h4M10 12h5M10 15.5h5" />
  </Svg>
);

export const SettingsIcon = () => (
  <Svg>
    <path d="M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1" />
    <circle class="d" cx="15" cy="7" r="2" />
    <circle cx="9" cy="12" r="2" />
    <circle cx="17" cy="17" r="2" />
  </Svg>
);

/** The rail's places (Arugula #1345) the icons above don't draw: the
 * Overview, four tiles of a dashboard; Machines, a screen on a stand. */
export const OverviewIcon = () => (
  <Svg>
    <rect class="d" x="4" y="4" width="7" height="9" rx="1.5" />
    <rect x="13" y="4" width="7" height="5" rx="1.5" />
    <rect x="4" y="15" width="7" height="5" rx="1.5" />
    <rect x="13" y="11" width="7" height="9" rx="1.5" />
  </Svg>
);

export const MachinesIcon = () => (
  <Svg>
    <rect class="d" x="3.5" y="4.5" width="17" height="11.5" rx="2" />
    <path d="M12 16v3.5M8 19.5h8" />
  </Svg>
);

/** Projects: a grid of four. */
export const ProjectsIcon = () => (
  <Svg>
    <rect x="4" y="4" width="6.5" height="6.5" rx="1.5" />
    <rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5" />
    <rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5" />
    <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5" />
  </Svg>
);

export const PlusIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M12 5v14M5 12h14" />
  </Svg>
);

// The workspace's (M108).

export const LinkIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1" />
    <path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" />
  </Svg>
);

/** One magnifier for the workspace and chat: the workspace's drew a little
 * smaller than chat's, so this sits between them (no more than a pixel off
 * either at the sizes they use). */
export const SearchIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <circle cx="10.5" cy="10.5" r="6.5" />
    <path d="M15.1 15.1 20.5 20.5" />
  </Svg>
);

/** Three dots, which draw as a fill and ignore the stroke. */
export const MoreIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="12" r="0.8" />
    <circle cx="12" cy="12" r="0.8" />
    <circle cx="18" cy="12" r="0.8" />
  </Svg>
);

export const BranchIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <circle cx="7" cy="6" r="2" />
    <circle cx="7" cy="18" r="2" />
    <circle cx="17" cy="8" r="2" />
    <path d="M7 8v8M17 10c0 4-6 3-9 6.5" />
  </Svg>
);

export const TabsIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <rect x="4" y="6" width="16" height="13" rx="2" />
    <path d="M4 10h16M9 6v4" />
  </Svg>
);

/** A page with a play mark in it: a prototype Doc's mark in a list (Arugula #830). */
export const PrototypeIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <path d="M10 9l5 3-5 3z" />
  </Svg>
);

/** nvim's mark (#1734): two uprights and the diagonal between them, as
 * a stroke. The pane header draws it for an nvim editor block, and the
 * swarm's preview beside an nvim's file. */
const NVIM_GLYPH = "M6 20V5l12 14V4M6 5l-2 2M18 19l2-2";

export const NvimIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d={NVIM_GLYPH} />
  </Svg>
);

/** Two corners out (focus), or in (restore). */
export const FocusIcon = ({ on, size }: { on: boolean } & Sized) => (
  <Svg size={size ?? "xs"}>{on ? <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" /> : <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />}</Svg>
);

export const ShareIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M4 12v7a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-7" />
    <path d="M16 6l-4-4-4 4" />
    <path d="M12 2v13" />
  </Svg>
);

// A PR's and an issue's block (item-block).

export const PrIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="6" r="2.5" />
    <circle cx="6" cy="18" r="2.5" />
    <circle cx="18" cy="18" r="2.5" />
    <path d="M6 8.5v7M18 15.5V10a3 3 0 0 0-3-3h-3m2-2.5L12 7l2 2.5" />
  </Svg>
);

// A PR's states (#1566), Octicons' shapes drawn on this grid: a draft's
// dotted branch, a closed one's cross, and the merge queue's line and ring.
// Open is PrIcon, merged MergeIcon.

export const PrDraftIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="6" r="2.5" />
    <circle cx="6" cy="18" r="2.5" />
    <circle cx="18" cy="18" r="2.5" />
    <path d="M6 8.5v7M18 5.5v.5M18 10.5v1" />
  </Svg>
);

export const PrClosedIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="6" r="2.5" />
    <circle cx="6" cy="18" r="2.5" />
    <circle cx="18" cy="18" r="2.5" />
    <path d="M6 8.5v7M18 11v4.5M15.5 3.5l5 5M20.5 3.5l-5 5" />
  </Svg>
);

export const MergeQueueIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="5" r="1.5" fill="currentColor" />
    <circle cx="6" cy="19" r="1.5" fill="currentColor" />
    <circle cx="16" cy="12" r="5" />
    <circle cx="16" cy="12" r="1.5" fill="currentColor" />
    <path d="M6 9.5v5" />
  </Svg>
);

export const IssueIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <circle cx="12" cy="12" r="9" />
    <circle cx="12" cy="12" r="1.5" fill="currentColor" />
  </Svg>
);

export const MergeIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <circle cx="6" cy="5" r="2.5" />
    <circle cx="6" cy="19" r="2.5" />
    <circle cx="18" cy="14" r="2.5" />
    <path d="M6 7.5v9M18 11.5C18 8 12 9 7.5 6.5" />
  </Svg>
);

const FORGE_PATH = {
  github: "M9 19c-5 1.5-5-2.5-7-3m14 6v-3.9a3.4 3.4 0 0 0-.9-2.6c3.100-.4 6.400-1.500 6.400-7A5.400 5.400 0 0 0 20 4.800 5.100 5.100 0 0 0 19.900 1S18.700.7 16 2.500a13.400 13.400 0 0 0-7 0C6.300.7 5.100 1 5.100 1A5.100 5.100 0 0 0 5 4.800a5.400 5.400 0 0 0-1.500 3.800c0 5.400 3.300 6.600 6.400 7A3.400 3.400 0 0 0 9 18.100V22",
  gitlab: "M12 21 3 14l2.500-8 2.500 6h8l2.500-6L21 14z",
  forgejo: "M7 4v6a3 3 0 0 0 3 3h4a3 3 0 0 0 3-3V4M12 13v7",
  arugula: "M12 3c5 0 9 4 9 9-4 0-9-1-9-9zM12 3C7 3 3 7 3 12c4 0 9-1 9-9zM12 21v-9",
};

/** Where an item lives: its forge's mark, or Arugula's own. */
export const SourceGlyph = ({ kind, size = "md" }: { kind: keyof typeof FORGE_PATH } & Sized) => (
  <Svg size={size}>
    <path d={FORGE_PATH[kind]} />
  </Svg>
);

// The bell: the header's Needs you, and a chat room's notifications. One
// outline in the text's colour, so it reads the same everywhere.

const Bell = ({ size, children }: { size: IconSize; children?: ComponentChildren }) => (
  <Svg size={size}>
    <path class="d" d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15z" />
    <path d="M10 20.5a2 2 0 0 0 4 0" />
    {children}
  </Svg>
);

export const BellIcon = ({ size = "lg" }: Sized) => <Bell size={size} />;

/** The bell, struck through: notifications off. */
export const BellOffIcon = ({ size = "lg" }: Sized) => (
  <Bell size={size}>
    <path d="M4 4l16 16" />
  </Bell>
);

// Chat's (UI audit #169, #501, #757), where a text glyph reads as something
// else or as nothing at 13px. They were drawn on a 16 grid at 1.4; these are
// the same shapes at 1.5 times the coordinates on the 24 grid, at 1.7.

export function BookmarkIcon({ on, size = "sm" }: { on?: boolean } & Sized) {
  return (
    <Svg size={size}>
      <path d="M6 3.75h12v16.5l-6-4.5-6 4.5z" fill={on ? "currentColor" : "none"} />
    </Svg>
  );
}

/** Add a reaction: a smiley, on the hover bar and the reaction row (#501; ☺
 * read as `@` at text size). */
export function ReactIcon({ size = "sm" }: Sized) {
  return (
    <Svg size={size}>
      <circle cx="12" cy="12" r="9.3" />
      <path d="M8.1 14.4c.9 1.65 2.25 2.4 3.9 2.4s3-.75 3.9-2.4" />
      <path d="M8.85 9.3v.9M15.15 9.3v.9" stroke-width="2.4" />
    </Svg>
  );
}

/** A machine's agent (#428): beside the machine in the `@` picker and in a
 * message that mentions it, and on the room's agents chip. */
export function MachineIcon({ size = "sm" }: Sized) {
  return (
    <Svg size={size} class="machine-icon">
      <rect x="4.5" y="8.25" width="15" height="10.5" rx="3" />
      <path d="M12 8.25V4.5M9.75 4.5h4.5" />
      <circle cx="9" cy="13.5" r="0.9" fill="currentColor" />
      <circle cx="15" cy="13.5" r="0.9" fill="currentColor" />
    </Svg>
  );
}

/** What the message menu's rows carry (#757): sized by the menu's lead
 * column, in place of the emoji they were. */
const Row = ({ children }: { children: ComponentChildren }) => <Svg size="md">{children}</Svg>;

export const QuoteIcon = () => (
  <Row>
    <path d="M4.5 6h7.5v6H8.25C8.25 15 6.75 16.5 4.5 17.25M13.5 6h7.5v6h-3.75c0 3-1.5 4.5-3.75 5.25" />
  </Row>
);

export const UnreadIcon = () => (
  <Row>
    <circle cx="12" cy="12" r="8.25" />
    <path d="M12 3.75v16.5" />
  </Row>
);

export const ClockIcon = () => (
  <Row>
    <circle cx="12" cy="12" r="8.25" />
    <path d="M12 7.5v4.8l3 1.95" />
  </Row>
);

/** A pushpin: a message pinned to a room, and a pinned session. */
export const PinIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M9 3.75h6l-.75 6 3 3.75H6.75l3-3.75zM12 13.5v6.75" />
  </Svg>
);

export const ThreadIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M9.75 5.25 4.5 10.5l5.25 5.25M4.5 10.5h9a6 6 0 0 1 6 6v2.25" />
  </Svg>
);

// The rest are Lucide's. Sizes are for the steps that use them: a caret or a
// fold beside text is `xs`, a bar button's icon `sm`, a menu's lead `md`.

/** A caret or a fold's arrow. `open` is for a fold: down while open, right
 * while closed. */
export const ChevronIcon = ({ dir = "down", open, size = "xs" }: { dir?: "down" | "right" | "up" | "left"; open?: boolean } & Sized) => {
  const d = open === undefined ? dir : open ? "down" : "right";
  return (
    <Svg size={size}>
      <path d={d === "down" ? "m6 9 6 6 6-6" : d === "right" ? "m9 18 6-6-6-6" : d === "left" ? "m15 18-6-6 6-6" : "m18 15-6-6-6 6"} />
    </Svg>
  );
};

/** A button that is only an icon. `label` is required and is both its `aria-label` and its
 * `title` (the hover tip), so the next one can't miss either; `title` says more on hover where
 * the tip is longer than the name. */
export const IconButton = ({ label, title, children, type = "button", class: extra, ...rest }: { label: string; title?: string } & Omit<JSX.IntrinsicElements["button"], "title" | "aria-label" | "label">) => (
  <button type={type} {...rest} class={extra ? `icon-btn ${extra}` : "icon-btn"} aria-label={label} title={title ?? label}>
    {children}
  </button>
);

/** The ▾ after a menu button's label, dim. */
export const Caret = ({ dir = "down" }: { dir?: "down" | "up" | "right" }) => (
  <span class="caret" aria-hidden="true">
    <ChevronIcon dir={dir} />
  </span>
);

export const CheckIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M20 6 9 17l-5-5" />
  </Svg>
);

/** A check in a circle. */
export const CheckCircleIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <circle cx="12" cy="12" r="9" />
    <path d="m8 12.5 3 3 5-6" />
  </Svg>
);

/** Two small boxes joined by an elbow arrow. */
export const LinksIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <rect x="3" y="3.5" width="6" height="5" rx="1" />
    <rect x="15" y="15.5" width="6" height="5" rx="1" />
    <path d="M6 8.5v4.5a2 2 0 0 0 2 2h4.5" />
    <path d="m11 12.5 2.5 2.5-2.5 2.5" />
  </Svg>
);

export const CloseIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M18 6 6 18" />
    <path d="m6 6 12 12" />
  </Svg>
);

/** Two arrows out along a diagonal (⤢). */
export const ExpandIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M15 3h6v6" />
    <path d="m21 3-7 7" />
    <path d="m3 21 7-7" />
    <path d="M9 21H3v-6" />
  </Svg>
);

/** Wants a sign-in: an MCP server of an agent's (Arugula #2392). */
export const LockIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <rect width="18" height="11" x="3" y="11" rx="2" ry="2" />
    <path d="M7 11V7a5 5 0 0 1 10 0v4" />
  </Svg>
);

/** Opens elsewhere (↗). */
export const ExternalIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M15 3h6v6" />
    <path d="M10 14 21 3" />
    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
  </Svg>
);

export const CommandIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3" />
  </Svg>
);

export const CopyIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <rect width="14" height="14" x="8" y="8" rx="2" ry="2" />
    <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
  </Svg>
);

/** A pencil. The message menu's Edit is this one. */
export const EditIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />
    <path d="m15 5 4 4" />
  </Svg>
);

export const StarIcon = ({ on, size = "sm" }: { on?: boolean } & Sized) => (
  <Svg size={size}>
    <path fill={on ? "currentColor" : "none"} d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z" />
  </Svg>
);

/** A choice's mark: a dot while it's the one, a ring while it isn't (● ○). */
export const DotIcon = ({ on = true, size = "sm" }: { on?: boolean } & Sized) => (
  <Svg size={size}>
    <circle cx="12" cy="12" r="4" fill={on ? "currentColor" : "none"} />
  </Svg>
);

// A thread's call (Arugula #1921): Lucide's phone, phone-off, mic and mic-off.
export const PhoneIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M13.832 16.568a1 1 0 0 0 1.213-.303l.355-.465A2 2 0 0 1 17 15h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2A18 18 0 0 1 2 4a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-.8 1.6l-.468.351a1 1 0 0 0-.292 1.233 14 14 0 0 0 6.392 6.384" />
  </Svg>
);

export const PhoneOffIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M10.1 13.9a14 14 0 0 0 3.732 2.668 1 1 0 0 0 1.213-.303l.355-.465A2 2 0 0 1 17 15h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2 18 18 0 0 1-12.728-5.272" />
    <path d="M22 2 2 22" />
    <path d="M4.76 13.582A18 18 0 0 1 2 4a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-.8 1.6l-.468.351a1 1 0 0 0-.292 1.233 14 14 0 0 0 .244.473" />
  </Svg>
);

export const MicIcon = ({ off, size = "sm" }: { off?: boolean } & Sized) =>
  off ? (
    <Svg size={size}>
      <path d="M12 19v3" />
      <path d="M15 9.34V5a3 3 0 0 0-5.68-1.33" />
      <path d="M16.95 16.95A7 7 0 0 1 5 12v-2" />
      <path d="M18.89 13.23A7 7 0 0 0 19 12v-2" />
      <path d="m2 2 20 20" />
      <path d="M9 9v3a3 3 0 0 0 5.12 2.12" />
    </Svg>
  ) : (
    <Svg size={size}>
      <path d="M12 19v3" />
      <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
      <rect x="9" y="2" width="6" height="13" rx="3" />
    </Svg>
  );

export const ReloadIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />
    <path d="M21 3v5h-5" />
  </Svg>
);

export const BackIcon = ({ size = "sm" }: Sized) => (
  <Svg size={size}>
    <path d="m12 19-7-7 7-7" />
    <path d="M19 12H5" />
  </Svg>
);

export const TrashIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M10 11v6" />
    <path d="M14 11v6" />
    <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
    <path d="M3 6h18" />
    <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
  </Svg>
);

export const ArrowIcon = ({ dir = "right", size = "sm" }: { dir?: "up" | "down" | "left" | "right" } & Sized) => (
  <Svg size={size}>
    {dir === "up" ? (
      <path d="m5 12 7-7 7 7M12 19V5" />
    ) : dir === "down" ? (
      <path d="M12 5v14m7-7-7 7-7-7" />
    ) : dir === "left" ? (
      <path d="M19 12H5m7 7-7-7 7-7" />
    ) : (
      <path d="M5 12h14m-7-7 7 7-7 7" />
    )}
  </Svg>
);

// The key bar's punctuation keys: drawn, so they read the same at any width.
export const PipeKeyIcon = ({ size = "lg" }: Sized) => (
  <Svg size={size}>
    <path d="M12 4v16" />
  </Svg>
);

export const TildeKeyIcon = ({ size = "lg" }: Sized) => (
  <Svg size={size}>
    <path d="M4 14c1.5-3 3.5-3.5 5.5-2s4 2 5.5 0.5 3-2.5 5-1.5" />
  </Svg>
);

export const SlashKeyIcon = ({ size = "lg" }: Sized) => (
  <Svg size={size}>
    <path d="M16 4 8 20" />
  </Svg>
);

// What chat's composer, Docs' callouts, the add-pane menu and the pane header draw. The callouts,
// the composer's and the bubble were on a 16 grid; they're the same shapes at 1.5 times the coordinates.

export type Alert = "note" | "tip" | "important" | "warning" | "caution";
const ALERT_ICON: Record<Alert, string[]> = {
  note: ["M12 2.625a9.375 9.375 0 1 0 0 18.75a9.375 9.375 0 1 0 0 -18.75", "M12 10.875v6", "M12 7.125v0.015"],
  tip: ["M8.25 15.75a6.375 6.375 0 1 1 7.5 0c-0.9 0.675 -1.125 1.5 -1.125 2.625h-5.25c0 -1.125 -0.225 -1.95 -1.125 -2.625", "M9.75 21.375h4.5"],
  important: ["M3 4.875c0 -1.05 0.825 -1.875 1.875 -1.875h14.25c1.05 0 1.875 0.825 1.875 1.875v10.5c0 1.05 -0.825 1.875 -1.875 1.875H10.5l-4.5 3.75v-3.75h-1.125C3.825 17.25 3 16.425 3 15.375z", "M12 6.75v4.5", "M12 14.25v0.015"],
  warning: ["M10.695 3.75a1.5 1.5 0 0 1 2.61 0l8.25 14.625a1.5 1.5 0 0 1 -1.305 2.25h-16.5a1.5 1.5 0 0 1 -1.305 -2.25z", "M12 9v4.875", "M12 17.25v0.015"],
  caution: ["M8.1 2.625h7.8l5.475 5.475v7.8l-5.475 5.475H8.1l-5.475 -5.475V8.1z", "M12 7.125v5.625", "M12 16.125v0.015"],
};

/** A Doc callout's glyph, stroked in its tone. */
export const CalloutIcon = ({ alert }: { alert: Alert }) => (
  <Svg size="md" class="md-callout-icon">
    {ALERT_ICON[alert].map((d) => (
      <path key={d} d={d} />
    ))}
  </Svg>
);

/** Quote lines from a pane: a pane with a prompt in it. */
export const QuotePaneIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <rect x="2.25" y="3.75" width="19.5" height="16.5" rx="2.25" />
    <path d="M6 9l3 3-3 3M12 15h6" />
  </Svg>
);

export const SendIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M3 3.75l18 8.25-18 8.25 2.7-8.25L3 3.75zm2.7 8.25h6.3" />
  </Svg>
);

export const AttachIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M19.8 11.4l-7.5 7.5a4.8 4.8 0 0 1 -6.75 -6.75l7.95 -7.95a3.15 3.15 0 0 1 4.5 4.5L9.9 16.5a1.5 1.5 0 0 1 -2.25 -2.25l7.05 -7.05" />
  </Svg>
);

export const DownloadIcon = ({ size = "md" }: Sized) => (
  <Svg size={size}>
    <path d="M12 3v12M6.75 10.5L12 15.75 17.25 10.5M4.5 20.25h15" />
  </Svg>
);

/** A speech bubble, filled: a room's mark on a card. */
export const BubbleIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <path d="M4.5 3.75h15a2.25 2.25 0 0 1 2.25 2.25v9a2.25 2.25 0 0 1 -2.25 2.25H10.5l-4.5 3.75V17.25H4.5A2.25 2.25 0 0 1 2.25 15V6A2.25 2.25 0 0 1 4.5 3.75z" fill="currentColor" stroke="none" />
  </Svg>
);

/** The activity drawer's pulse. */
export const PulseIcon = ({ size = "xs" }: Sized) => (
  <Svg size={size}>
    <path d="M3 12h4l3-8 4 16 3-8h4" />
  </Svg>
);

/** What a block of each type draws in its pane's header (UI audit #177):
 * every glyph a `KINDS` row names, and a forge's issue and an nvim editor. */
const PANE_GLYPH: Record<KindGlyph | "nvim" | "issue" | "native-issue", string> = {
  terminal: "M4 6l6 6-6 6M12 18h8",
  remote: "M3 4h18v12H3zM7 8l3 2-3 2M12 12h4M8 20h8M12 16v4",
  agent: "M7 8h10v11H7zM12 8V4M9 12h1M14 12h1M10 16h4",
  chat: "M4 5h16v11H9l-5 4z",
  team_chat: "M3 4h12v9H7l-4 3zM18 8h3v11l-3-3h-7v-3",
  editor: "M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16",
  // nvim's mark: two uprights and the diagonal between them.
  nvim: NVIM_GLYPH,
  file: "M6 3h8l4 4v14H6zM14 3v5h4M10.5 12l-2 2.5 2 2.5M13.5 12l2 2.5-2 2.5",
  doc: "M5 3h14v18H5zM8 7h8M8 11h8M8 15h5",
  diff: "M6 3v18M18 3v18M3 8h6M15 16h6M18 13v6",
  browser: "M3 5h18v14H3zM3 9h18M6 7h1M9 7h1",
  pr: "M6 3a2 2 0 1 0 0 4a2 2 0 1 0 0-4M6 7v10M6 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4M18 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4M18 17V9a3 3 0 0 0-3-3h-4M13 4l-2 2 2 2",
  issue: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 10.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3",
  "native-issue": "M4 4h16v16H4zM12 10.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3",
  workspace: "M12 3l9 5-9 5-9-5zM3 13l9 5 9-5",
  app: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM16.5 13v7M13 16.5h7",
  invite: "M9 5a3 3 0 1 0 0 6a3 3 0 1 0 0-6M3 20c0-3.3 2.7-5.5 6-5.5s6 2.2 6 5.5M19 8v6M16 11h6",
  agents: "M3 10h8v8H3zM13 10h8v8h-8zM7 10V6M17 10V6M6 14h.5M8.5 14h.5M16 14h.5M18.5 14h.5",
  // A board's lanes: three columns of cards.
  board: "M3 4h18v16H3zM9 4v16M15 4v16M5 7h2M11 7h2M17 7h2M5 10h2M11 10h2",
  // Someone else's page in ours: a frame inside a frame.
  embed: "M3 4h18v16H3zM7 8h10v8H7z",
};

export const PaneTypeIcon = ({ type }: { type: string }) => (
  <Svg size="sm" data-pane-glyph={type}>
    <path d={(PANE_GLYPH as Partial<Record<string, string>>)[type] ?? PANE_GLYPH.terminal} />
  </Svg>
);

export type Kind = "shell" | "agent" | "chat" | "editor" | "changes" | "port" | "pr" | "issue" | "web" | "conversation";
const KIND_PATH: Record<Kind, string> = {
  shell: "M4 4h16v16H4z M7 9l3 3-3 3 M13 16h4",
  agent: "M5 8h14v12H5z M12 8V4 M9 4h6 M8 12h1 M15 12h1 M9 16h6",
  chat: "M4 5h16v11H9l-5 4z M8 9h8 M8 12h5",
  editor: "M6 3h8l4 4v14H6z M14 3v5h4 M9 12h6 M9 16h6",
  changes: "M7 7v10 M9 5h7v12 M7 3a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M7 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M16 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4",
  port: "M3 12h18 M12 3c-6 6-6 12 0 18 M12 3c6 6 6 12 0 18 M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18",
  pr: "M6 7v10 M6 3a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M6 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M18 17a2 2 0 1 0 0 4a2 2 0 1 0 0-4 M18 17V9a3 3 0 0 0-3-3h-4 M13 4l-2 2 2 2",
  issue: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18 M12 8v5 M12 16v.5",
  web: "M3 5h18v14H3z M3 9h18 M6 7h.5 M8.5 7h.5",
  conversation: "M4 4h12v9H8l-4 3z M10 16v1h6l4 3v-9h-4",
};

/** The add-pane menu's tile for each kind (its size is the tile's, in CSS). */
export const KindIcon = ({ kind }: { kind: Kind }) => (
  <Svg size="lg" class="add-pane-kind-icon">
    <path d={KIND_PATH[kind]} />
  </Svg>
);
