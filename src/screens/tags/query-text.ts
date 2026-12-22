import { commands, type SearchQuery } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { conditionsOf, conditionsText } from "$lib/app/query";

/** A search in words: "첫째 + 2023년". Empty when nothing in it has a name any more. */
export async function queryText(query: SearchQuery): Promise<string> {
  const answer = await commands.describeQuery(query);
  if (answer.status === "error") return "";
  const names = { people: new Map(answer.data.people), places: new Map(answer.data.places) };
  return conditionsText(conditionsOf(query, library.tags, names));
}
