/** Search conditions as chips and words: `첫째 + 바다 또는 산 + 2023년`. */
import type {
  DateCondition,
  PersonId,
  PlaceId,
  SearchQuery,
  Suggestion,
  SuggestionTarget,
  Tag,
  TagValueRef,
} from "$lib/api";
import { findValue, rangeText, valueName } from "$lib/text";

export const emptyQuery: SearchQuery = {
  people: [],
  values: [],
  dates: [],
  dateSources: [],
  places: [],
  accounts: [],
  unsure: "hide",
};

export type ConditionKind = "person" | "value" | "place" | "account" | "date";

export type Condition = {
  key: string;
  kind: ConditionKind;
  label: string;
  /** How it is tied to the condition before it. */
  joiner: "+" | "또는" | null;
  /** The query without it. */
  without: SearchQuery;
  /** Set for yes/no tags: the same condition with the other answer. */
  opposite?: { label: string; query: SearchQuery };
};

/** What a condition is called when its person, tag or place was deleted. */
const NAMELESS = "…";

type Names = { people: Map<PersonId, string>; places: Map<PlaceId, string> };

export function hasConditions(query: SearchQuery): boolean {
  const { people, values, dates, places, accounts } = query;
  return people.length + values.length + dates.length + places.length + accounts.length > 0;
}

export function dateLabel(date: DateCondition): string {
  if (date.type === "unknown") return "날짜 모름";
  if (date.type === "monthUnknown") return `${date.year}년 · 월 모름`;
  return rangeText(date.from, date.to);
}

const drop = <T>(list: T[], item: T) => list.filter((other) => other !== item);

/**
 * In the order people, tags, places, accounts, dates whatever the order they were added
 * in, so that "+" and "또는" read as the search works.
 */
export function conditionsOf(query: SearchQuery, tags: Tag[], names: Names): Condition[] {
  const conditions: Condition[] = [];
  const put = (kind: ConditionKind, key: string, label: string, isAlternative: boolean) => {
    const joiner = conditions.length === 0 ? null : isAlternative ? "또는" : "+";
    const condition: Condition = { kind, key: `${kind}:${key}`, label, joiner, without: query };
    conditions.push(condition);
    return condition;
  };

  for (const id of query.people) {
    put("person", `${id}`, names.people.get(id) ?? NAMELESS, false).without = {
      ...query,
      people: drop(query.people, id),
    };
  }

  const tagIds = [...new Set(query.values.map((value) => value.tag))];
  for (const id of tagIds) {
    const tag = tags.find((candidate) => candidate.id === id);
    query.values
      .filter((ref) => ref.tag === id)
      .forEach((ref, i) => {
        const value = tag && findValue(tag, ref.value);
        const label = tag && value ? valueName(tag, value) : NAMELESS;
        const condition = put("value", `${ref.value}`, label, i > 0);
        condition.without = { ...query, values: drop(query.values, ref) };
        const other = tag?.kind === "yesNo" && tag.values.find((v) => v.id !== ref.value);
        if (tag && other) {
          const swapped: TagValueRef = { tag: id, value: other.id };
          const values = query.values.map((v) => (v === ref ? swapped : v));
          condition.opposite = { label: valueName(tag, other), query: { ...query, values } };
        }
      });
  }

  query.places.forEach((id, i) => {
    put("place", `${id}`, names.places.get(id) ?? NAMELESS, i > 0).without = {
      ...query,
      places: drop(query.places, id),
    };
  });
  query.accounts.forEach((name, i) => {
    put("account", name, name, i > 0).without = { ...query, accounts: drop(query.accounts, name) };
  });
  query.dates.forEach((date, i) => {
    const dates = drop(query.dates, date);
    put("date", dateLabel(date), dateLabel(date), i > 0).without = {
      ...query,
      dates,
      // Sources narrow a date condition; without one nobody could see or undo them.
      dateSources: dates.length > 0 ? query.dateSources : [],
    };
  });
  return conditions;
}

/** Without those that have no name any more, still tied to each other as the search works. */
export function knownOf(conditions: Pick<Condition, "label" | "joiner">[]) {
  const known: Pick<Condition, "label" | "joiner">[] = [];
  let skippedPlus = false;
  for (const { label, joiner } of conditions) {
    if (label === NAMELESS) {
      skippedPlus ||= joiner === "+";
      continue;
    }
    known.push({ label, joiner: known.length === 0 ? null : skippedPlus ? "+" : joiner });
    skippedPlus = false;
  }
  return known;
}

export function conditionsText(conditions: Pick<Condition, "label" | "joiner">[]): string {
  return conditions.map(({ label, joiner }) => (joiner ? ` ${joiner} ${label}` : label)).join("");
}

export function addTarget(query: SearchQuery, target: SuggestionTarget): SearchQuery {
  switch (target.type) {
    case "person":
      if (query.people.includes(target.id)) return query;
      return { ...query, people: [...query.people, target.id] };
    case "value":
      if (query.values.some((value) => value.value === target.value.value)) return query;
      return { ...query, values: [...query.values, target.value] };
    case "place":
      if (query.places.includes(target.id)) return query;
      return { ...query, places: [...query.places, target.id] };
    case "account":
      if (query.accounts.includes(target.name)) return query;
      return { ...query, accounts: [...query.accounts, target.name] };
    case "date": {
      const { from, to } = target;
      const known = query.dates.some((d) => d.type === "range" && d.from === from && d.to === to);
      if (known) return query;
      return { ...query, dates: [...query.dates, { type: "range", from, to }] };
    }
  }
}

/** The name of a suggestion; dates come as `2023-05`. */
export const targetLabel = (target: SuggestionTarget, label: string, tags: Tag[]): string => {
  if (target.type === "date") return rangeText(target.from, target.to);
  if (target.type !== "value") return label;
  const tag = tags.find((candidate) => candidate.id === target.value.tag);
  const value = tag && findValue(tag, target.value.value);
  return tag && value ? valueName(tag, value) : label;
};

/** Built-in tags that show what can be found, as long as they are called so. */
export const EXAMPLE_TAGS = ["음식", "스크린샷"];
/** With people, places and a year. */
export const EXAMPLE_COUNT = EXAMPLE_TAGS.length + 3;

/** 사람, 장소, 음식, 스크린샷, 2019년: those that find a photo now. */
export function searchExamples(items: Suggestion[], tags: Tag[], hasPlaces: boolean): string[] {
  const found = items.filter(({ photos }) => photos > 0);
  const names = found.flatMap(({ target, label }) =>
    target.type === "value" ? [targetLabel(target, label, tags)] : [],
  );
  const date = found.find(({ target }) => target.type === "date");
  return [
    ...(found.some(({ target }) => target.type === "person") ? ["사람"] : []),
    ...(hasPlaces ? ["장소"] : []),
    ...EXAMPLE_TAGS.filter((name) => names.includes(name)),
    ...(date ? [targetLabel(date.target, date.label, tags)] : []),
  ];
}
