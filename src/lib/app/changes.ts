import { commands, type Change, type ChangeId, type Outcome } from "$lib/api";
import { attempt, library } from "./library.svelte";
import { photoCount } from "$lib/text";
import { say, withdraw } from "./toasts.svelte";

/** The "취소" on screen, for the last step only. */
let last: { id: Change["id"]; action: Parameters<typeof withdraw>[0] } | null = null;

/**
 * Call after a step that can be taken back but says nothing, instead of
 * `library.changed(true)`: an older "취소" on screen would no longer work.
 */
export function changedQuietly() {
  if (last) withdraw(last.action);
  last = null;
  library.changed(true);
}

/**
 * After a change that may not be from here: once groups of faces were made again, merging or
 * moving them can no longer be taken back, so the "취소" goes too.
 */
export async function withdrawOutdated() {
  const offer = last;
  if (!offer) return;
  const newest = await commands.getLastChange();
  if (newest.status === "error" || newest.data?.id === offer.id || last !== offer) return;
  withdraw(offer.action);
  last = null;
}

/**
 * Runs something the user can take back: shows the result and a toast with "취소".
 * Returns whether it worked.
 */
export async function change(
  outcome: Promise<Outcome<Change>>,
  text: (change: Change) => string,
): Promise<boolean> {
  const done = await attempt(outcome);
  if (!done) return false;
  // Everything was like that already: nothing to say or take back.
  if (done.count === 0) return true;
  offerBack(done, text(done));
  return true;
}

/** Says what was done, with a "취소" that takes back only this. */
export function offerBack({ id }: Change, text: string) {
  library.changed(true);
  const action = { label: "취소", run: () => void undo(id) };
  last = { id, action };
  say(text, action);
}

/** Says what it was: after a save or an analysis it is not what the user did last. */
export function undoneText({ kind, count }: Pick<Change, "kind" | "count">): string {
  switch (kind) {
    case "tags":
      return `사진 ${photoCount(count)}의 태그를 되돌렸어요`;
    case "people":
      return `사진 ${photoCount(count)}의 인물을 되돌렸어요`;
    case "dates":
      return `사진 ${photoCount(count)}의 날짜를 되돌렸어요`;
    case "review":
      return `사진 ${photoCount(count)}을 확인하기 전으로 되돌렸어요`;
    case "merge":
      return "합친 사람을 다시 나눴어요";
    case "split":
      return "옮긴 얼굴을 되돌렸어요";
    case "pairAnswer":
      return "같은 사람인지 한 답을 되돌렸어요";
    case "name":
      return "이름을 전으로 되돌렸어요";
    case "newPerson":
      return "새로 만든 사람을 없앴어요";
    case "tagEnabled":
      return "태그 켜기·끄기를 되돌렸어요";
    case "strictness":
      return "태그의 확실한 정도를 되돌렸어요";
    case "question":
      return "태그의 기준을 되돌렸어요";
  }
}

/** Takes back the last step of any kind, or this one and nothing done after it. */
export async function undo(change: ChangeId | null = null) {
  const newest = await commands.getLastChange();
  if (newest.status === "ok" && !newest.data) return say("취소할 것이 없어요");
  const undone = await attempt(commands.undo(change));
  if (!undone) return;
  library.changed(true);
  say(undoneText(undone));
}
