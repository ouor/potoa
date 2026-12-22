import type { Tag, TagValue } from "$lib/api";

/** Asked by itself: own tags, and built-in ones with another question. */
export const isSeparate = (tag: Tag) => tag.builtin == null || tag.edited;

export function progressOf({ counts }: Tag) {
  const { auto, unsure, confirmed, notApplicable, failed, notAnalyzed, toReview } = counts;
  const analyzed = auto + unsure + confirmed + notApplicable + failed;
  const share = analyzed > 0 ? toReview / analyzed : 0;
  return { analyzed, total: analyzed + notAnalyzed, share };
}

/** More than this is a lot of work, and usually a sign of an unclear question (PRD REV-7). */
export const MANY = 0.2;
export const percent = (share: number) => `${Math.round(share * 100)}%`;

/** Whether the answers of now belong to an earlier question. */
export const isOutdated = (tag: Tag) =>
  tag.edited && tag.applied !== "everything" && tag.counts.outdated > 0;

/** What a person chooses from; "모르겠음" is always the last choice, on key 0. */
export const choicesOf = (tag: Tag) => tag.values.filter((value) => value.role !== "unknown");
export const unknownOf = (tag: Tag): TagValue | undefined =>
  tag.values.find((value) => value.role === "unknown");
