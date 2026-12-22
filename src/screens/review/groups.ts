import type { ReviewGroup, Tag, TagId } from "$lib/api";
import { findValue } from "$lib/text";

export type TagQuestions = { tag: TagId; groups: ReviewGroup[] };

/**
 * Questions together by tag, tags with the most photos first. Within a tag what is in the
 * photo comes before what is not ("음식 사진인가요?", then "음식이 없는 사진인가요?"), then
 * the question with the most photos.
 */
export function byTag(
  groups: ReviewGroup[],
  tagOf: (id: TagId) => Tag | undefined,
): TagQuestions[] {
  const tags = new Map<TagId, ReviewGroup[]>();
  for (const group of groups) tags.set(group.tag, [...(tags.get(group.tag) ?? []), group]);
  const sum = (some: ReviewGroup[]) => some.reduce((total, group) => total + group.photos, 0);
  const isAbsence = ({ tag, value }: ReviewGroup) => {
    const known = tagOf(tag);
    const role = known && findValue(known, value)?.role;
    return role === "no" || role === "none" ? 1 : 0;
  };
  return [...tags]
    .map(([tag, some]) => ({
      tag,
      groups: some.sort((a, b) => isAbsence(a) - isAbsence(b) || b.photos - a.photos),
    }))
    .sort((a, b) => sum(b.groups) - sum(a.groups));
}
