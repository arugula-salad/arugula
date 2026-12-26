// The chief of staff's grant card (Arugula #2420) lists what Start gives in
// plain words, folded behind "What it can do": one line for each grant Allow
// sends, in its order, and each in words, never a power's code, for every
// grant its template needs (CHARACTERS.cos.grants), whatever the reader's
// role. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cosMissing, cosNeeds, needList, NEED_WORDS } from "../src/platform/settings/grants.ts";
import { CHARACTERS } from "../src/shared/proto.gen.ts";

const where = (n) => (n.scope.kind === "project" ? "Factorio mods" : "your DMs");
const roles = [undefined, "owner", "editor", "viewer"];

test("every power the chief of staff's template needs has words", () => {
  const { dms, project } = CHARACTERS.cos.grants;
  for (const power of [...dms, ...project]) assert.ok(NEED_WORDS[power], `${power} has no words: the card would show its code`);
});

test("the card's list is one line per grant Start gives, in its order, in words", () => {
  for (const role of roles) {
    for (const project of ["", "prj_1"]) {
      const give = cosNeeds(project, role);
      const lines = needList(give, where);
      assert.equal(lines.length, give.length, `${role} ${project}`);
      give.forEach((n, i) => assert.equal(lines[i], `${NEED_WORDS[n.power]} in ${where(n)}`));
      for (const l of lines) assert.doesNotMatch(l, /\b[a-z]+\.[a-z]+\b/, `a power's code in "${l}"`);
      // No two grants read the same, so each line names one grant.
      assert.equal(new Set(lines).size, lines.length, `${role} ${project}`);
    }
  }
});

test("what's missing, the card's grants, lists the same way", () => {
  const missing = cosMissing([], "m_laptop", "prj_1", "owner");
  assert.deepEqual(missing, cosNeeds("prj_1", "owner"));
  assert.deepEqual(needList(missing, where), cosNeeds("prj_1", "owner").map((n) => `${NEED_WORDS[n.power]} in ${where(n)}`));
});
