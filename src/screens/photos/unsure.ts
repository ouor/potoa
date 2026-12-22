import {
  commands,
  type PersonId,
  type PhotoId,
  type SearchQuery,
  type Tag,
  type TagValue,
} from "$lib/api";

export type UnsureCondition =
  { type: "person"; id: PersonId } | { type: "value"; tag: Tag; value: TagValue };

/**
 * The one condition a photo matches only as unsure, or `null` when there are several. The
 * search result says that a photo is unsure but not why, so its details are read.
 */
export async function unsureCondition(
  photo: PhotoId,
  query: SearchQuery,
  tags: Tag[],
): Promise<UnsureCondition | null> {
  const result = await commands.getPhoto(photo);
  if (result.status === "error") return null;
  const { data } = result;
  const found: UnsureCondition[] = query.people
    .filter((id) => !data.people.some((person) => person.id === id))
    .map((id) => ({ type: "person", id }));
  for (const id of new Set(query.values.map((value) => value.tag))) {
    const answer = data.tags.find((candidate) => candidate.tag === id);
    const tag = tags.find((candidate) => candidate.id === id);
    if (!tag || answer?.state !== "unsure") continue;
    const wanted = query.values.filter((value) => value.tag === id);
    const asked = wanted.find((value) => value.value === answer.value) ?? wanted[0];
    const value = tag.values.find((candidate) => candidate.id === asked?.value);
    if (value) found.push({ type: "value", tag, value });
  }
  return found.length === 1 ? (found[0] ?? null) : null;
}
