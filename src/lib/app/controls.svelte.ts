import type { JobKind } from "$lib/api";
import { untrack } from "svelte";

/** Jobs whose buttons are on the screen itself. */
let kinds = $state.raw<readonly JobKind[]>([]);

/** The status bar leaves its button out then: one "일시정지" on a screen is enough (RUN-13). */
export const hasButtons = (kind: JobKind) => kinds.includes(kind);

/** For an effect of the part of a screen that has the buttons. */
export function bringButtons(kind: JobKind): () => void {
  untrack(() => (kinds = [...kinds, kind]));
  return () => untrack(() => (kinds = kinds.toSpliced(kinds.indexOf(kind), 1)));
}
