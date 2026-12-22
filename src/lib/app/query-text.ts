import { commands, type SearchQuery } from "$lib/api";
import { library } from "./library.svelte";
import { conditionsOf, conditionsText, knownOf } from "./query";

/**
 * A search in words: "첫째 + 2023년", without what was deleted since. Empty when nothing
 * in it has a name any more.
 */
export async function queryText(query: SearchQuery): Promise<string> {
  const answer = await commands.describeQuery(query);
  if (answer.status === "error") return "";
  const names = { people: new Map(answer.data.people), places: new Map(answer.data.places) };
  return conditionsText(knownOf(conditionsOf(query, library.tags, names)));
}
