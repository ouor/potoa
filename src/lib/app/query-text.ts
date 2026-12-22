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
  // "제주특별자치도 제주시" says nothing more next to "제주특별자치도".
  const places = answer.data.places.filter(
    ([, name]) => !answer.data.places.some(([, other]) => name.startsWith(`${other} `)),
  );
  const names = { people: new Map(answer.data.people), places: new Map(places) };
  return conditionsText(knownOf(conditionsOf(query, library.tags, names)));
}
