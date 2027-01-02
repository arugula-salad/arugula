// A work frame's fold (./width, P11, Arugula #2469), for its parts: the
// list (./work-list) folds by it, the agent column (./work-frame) folds by
// it and tells the frame whether ✦ fills it. Its own file, as both of them
// read it.

import { createContext } from "preact";
import { useContext, useEffect, useState } from "preact/hooks";
import { agentFlown, foldNow, onAgentFly, onFold, type Fold } from "./width";

/** Who the frame's agent column shows: none drawn, ✦ filling it, or someone else in charge. */
export type Column = "none" | "chief" | "other";

export interface FrameFold {
  /** The window's fold; null on a phone, or outside a work frame. */
  fold: Fold | null;
  column: Column;
  /** The column says who it shows, as it draws. */
  setColumn: (c: Column) => void;
}

export const FrameFoldContext = createContext<FrameFold>({ fold: null, column: "none", setColumn: () => {} });

export const useFrameFold = () => useContext(FrameFoldContext);

/** The window's fold, kept current. */
export function useFold(): Fold | null {
  const [fold, setFold] = useState(foldNow);
  useEffect(() => {
    setFold(foldNow());
    return onFold(() => setFold(foldNow()));
  }, []);
  return fold;
}

/** Whether the folded agent column is open over the thing, kept current. */
export function useAgentFlown(): boolean {
  const [flown, setFlown] = useState(agentFlown);
  useEffect(() => {
    setFlown(agentFlown());
    return onAgentFly(() => setFlown(agentFlown()));
  }, []);
  return flown;
}
