/** A phone, in either orientation (Arugula #1608): a window up to 700px
 * wide (a phone upright, or a narrow window on a computer, as before), or a
 * touch screen whose short side is under 500px (a phone on its side). A
 * tablet's short side is longer, and a mouse's window is a phone by its width
 * alone. The CSS's phone rules are this query, written out (CSS has no
 * variables in a media query): grep it to find them. */
export const PHONE = "(max-width: 700px), (pointer: coarse) and (max-height: 500px)";

/** A phone on its side by its short side, either way up: the part of
 * `PHONE` a narrower width rule (a menu's sheet, 600px) adds to its own. */
export const SHORT_TOUCH = "(pointer: coarse) and (max-height: 500px)";

/** A phone on its side (Arugula #1608): its places are a slim rail down
 * the left rather than the bar along the bottom. */
export const PHONE_LANDSCAPE = "(pointer: coarse) and (max-height: 500px) and (orientation: landscape)";

/** A window too narrow for a place's list, its main column and a column
 * beside that (Arugula #1618): what would open beside takes the main
 * column's place instead, as on a phone. A tablet, or a computer's narrow
 * window. The one width rule besides `PHONE`; the CSS's are this query,
 * written out. */
export const MID = "(max-width: 1000px)";
