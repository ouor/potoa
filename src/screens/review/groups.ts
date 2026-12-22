import type { ReviewGroup, TagId } from "$lib/api";

/** Questions together by tag; tags and their questions with the most photos first. */
export function byTag(groups: ReviewGroup[]): { tag: TagId; groups: ReviewGroup[] }[] {
  const tags = new Map<TagId, ReviewGroup[]>();
  for (const group of groups) tags.set(group.tag, [...(tags.get(group.tag) ?? []), group]);
  const sum = (some: ReviewGroup[]) => some.reduce((total, group) => total + group.photos, 0);
  return [...tags]
    .map(([tag, some]) => ({ tag, groups: some.sort((a, b) => b.photos - a.photos) }))
    .sort((a, b) => sum(b.groups) - sum(a.groups));
}
