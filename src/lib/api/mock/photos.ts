/** Search, the detail view, tags and dates of photos, and undo. */
import type {
  Condition,
  EditQuestion,
  PersonId,
  PhotoDetail,
  SearchQuery,
  Suggestion,
} from "../bindings";
import { byId, changed, fail, find, last, ok, photos, undoLast, type Answers } from "./core";
import {
  accounts,
  countSources,
  dateOf,
  PEOPLE,
  placeName,
  places,
  search,
  TAGS,
  type Photo,
} from "./library";
import { clusterOf, countPeopleToDo, faceless, faceQuestion } from "./people";
import { toReview } from "./review";
import { scene } from "./scenes";

function without(query: SearchQuery, condition: Condition): SearchQuery {
  switch (condition.type) {
    case "person":
      return { ...query, people: query.people.filter((id) => id !== condition.id) };
    case "tag":
      return { ...query, values: query.values.filter((v) => v.tag !== condition.id) };
    case "dates":
      return { ...query, dates: [], dateSources: [] };
    case "places":
      return { ...query, places: [] };
    case "accounts":
      return { ...query, accounts: [] };
  }
}

/** 0 the same, 1 starts with the text, 2 contains it, 3 only the name of the tag does. */
function fit({ label }: Suggestion, text: string): number {
  const at = label.toLowerCase().indexOf(text.trim().toLowerCase());
  if (at < 0) return 3;
  if (at > 0) return 2;
  return label.length === text.trim().length ? 0 : 1;
}

function suggestions(text: string, query: SearchQuery): Suggestion[] {
  const count = (change: Partial<SearchQuery>) =>
    search(photos, { ...query, ...change, unsure: "hide" }).sureCount;
  const has = (label: string) => label.toLowerCase().includes(text.trim().toLowerCase());
  const people = [...PEOPLE]
    .filter(([id, name]) => has(name) && !query.people.includes(id))
    .map(([id, label]): Suggestion => {
      const found = count({ people: [...query.people, id] });
      return { target: { type: "person", id }, label, photos: found };
    });
  const values = TAGS.filter((tag) => tag.enabled).flatMap((tag) =>
    tag.values
      .filter((v) => v.role === "yes" || v.role === "normal")
      .filter((v) => has(v.role === "yes" ? tag.name : v.label) || (text !== "" && has(tag.name)))
      .filter((v) => !query.values.some((chosen) => chosen.value === v.id))
      .map((v): Suggestion => {
        const value = { tag: tag.id, value: v.id };
        const others = query.values.filter((chosen) => chosen.tag !== tag.id);
        const same = query.values.filter((chosen) => chosen.tag === tag.id);
        const found = count({ values: [...others, ...same, value] });
        const label = v.role === "yes" ? tag.name : v.label;
        return { target: { type: "value", value }, label, photos: found };
      }),
  );
  if (text === "") values.sort((a, b) => b.photos - a.photos);
  // The typed label itself comes before others of the same tag.
  else values.sort((a, b) => Number(has(b.label)) - Number(has(a.label)));

  const typed = /^(\d{4})(?:\D*(\d{1,2}))?\D*$/.exec(text.trim());
  const known = new Set(photos.flatMap((p) => dateOf(p)?.value.slice(0, 7) ?? []));
  const years = [...new Set([...known].map((d) => d.slice(0, 4)))].sort().reverse();
  const month = typed?.[2] ? `${typed[1]}-${typed[2].padStart(2, "0")}` : null;
  const wanted = month
    ? [month]
    : typed
      ? [
          typed[1] as string,
          ...[...known]
            .filter((d) => d.startsWith(`${typed[1]}-`))
            .sort()
            .reverse(),
        ]
      : /^\d+$/.test(text) || text === ""
        ? years.filter((y) => y.startsWith(text))
        : [];
  const dates = wanted
    .filter((d) => known.has(d) || years.includes(d))
    .map((from): Suggestion => {
      const found = count({ dates: [{ type: "range", from, to: from }] });
      return { target: { type: "date", from, to: from }, label: from, photos: found };
    });
  const where = !scene.places || text === "" ? [] : places().filter((p) => has(p.name));
  const from = text === "" ? [] : accounts().filter((name) => has(name));
  const found = [
    people,
    values,
    dates,
    where.map(({ id, name }): Suggestion => {
      return { target: { type: "place", id }, label: name, photos: count({ places: [id] }) };
    }),
    from.map((name): Suggestion => {
      const found = count({ accounts: [name] });
      return { target: { type: "account", name }, label: name, photos: found };
    }),
  ].flatMap((group) => group.filter((s) => s.photos > 0 || text !== "").slice(0, 5));
  if (text === "") return found.slice(0, 15);
  return found.sort((a, b) => fit(a, text) - fit(b, text) || b.photos - a.photos).slice(0, 12);
}

function detail(photo: Photo): PhotoDetail {
  const isFaceless = ([, state]: [PersonId, string]) => state === "faceless";
  const people = [...photo.people].filter(([, state]) => state !== "unsure");
  people.sort((a, b) => Number(isFaceless(a)) - Number(isFaceless(b)));
  const named = people.filter((person) => !isFaceless(person));
  const unsurePeople = [...photo.people].filter(([, state]) => state === "unsure");
  return {
    id: photo.id,
    format: photo.file.endsWith("HEIC") ? "heic" : "jpeg",
    width: photo.picture.width,
    height: photo.picture.height,
    date: dateOf(photo),
    automaticDate: photo.automatic,
    place: photo.place,
    accounts: photo.account ? [photo.account] : [],
    tags: TAGS.filter((tag) => tag.enabled).map((tag) => {
      const answer = photo.answers.get(tag.id);
      if (!answer) {
        return {
          tag: tag.id,
          state: "notAnalyzed",
          value: null,
          probability: null,
          outdated: false,
        };
      }
      return { tag: tag.id, ...answer, outdated: tag.id === 10 };
    }),
    faces: photo.picture.faces.map((area, i) => ({
      id: photo.id * 10 + i,
      cluster: clusterOf(photo.id * 10 + i),
      person: named[i]?.[0] ?? null,
      area,
    })),
    people: people.map(([id, state]) => ({
      id,
      name: PEOPLE.get(id) ?? "",
      confirmed: state === "yes" || state === "faceless",
    })),
    unsurePeople: unsurePeople.map(([id]) => ({
      id,
      name: PEOPLE.get(id) ?? "",
      confirmed: false,
    })),
    peopleWithoutFace: faceless(photo),
    faceQuestion: faceQuestion(photo),
    files: [
      {
        id: photo.id * 2,
        path: `D:\\${photo.folder}\\${photo.file}`,
        available: true,
        saved: photo.id % 4 === 0 ? "changedSince" : "notSaved",
        originalKeywords: photo.id % 5 === 0 ? ["가족여행"] : [],
      },
      ...(photo.copy
        ? [
            {
              id: photo.id * 2 + 1,
              path: photo.copy,
              available: photo.id % 2 === 0,
              saved: "notSaved" as const,
              originalKeywords: [],
            },
          ]
        : []),
    ],
  };
}

/** Files that look like edited versions of photos that are gone. */
let editQuestions: EditQuestion[] = photos
  .slice(30, 30 + (scene.editQuestions ?? 0))
  .map(({ id }) => ({ oldPhoto: id, newPhoto: id + 1 }));

export const photoAnswers: Answers = {
  getLibrarySummary: () =>
    ok({
      photos: photos.length,
      dates: countSources(photos),
      undated: photos.filter((p) => !dateOf(p)).length,
      withPlace: photos.filter((p) => p.place.length > 0).length,
      newPhotos: scene.newPhotos ?? 0,
      editQuestions: editQuestions.length,
      toReview: toReview(photos).tags,
      peopleToDo: countPeopleToDo(),
    }),
  listEditQuestions: () => ok(editQuestions),
  answerEditQuestion: (question) => {
    editQuestions = editQuestions.filter((other) => other.oldPhoto !== question.oldPhoto);
    return ok(null);
  },
  searchPhotos: (query) => (scene.broken ? fail("internal") : ok(search(photos, query))),
  suggest: (text, query) => {
    const items = suggestions(text, query);
    const noPlaces = !scene.places && places().some((p) => text !== "" && p.name.includes(text));
    return ok({ items, noPlaces });
  },
  relaxQuery: (query) => {
    const conditions: Condition[] = [
      ...query.people.map((id): Condition => ({ type: "person", id })),
      ...[...new Set(query.values.map((v) => v.tag))].map((id): Condition => ({ type: "tag", id })),
    ];
    if (query.dates.length > 0) conditions.push({ type: "dates" });
    if (query.places.length > 0) conditions.push({ type: "places" });
    if (query.accounts.length > 0) conditions.push({ type: "accounts" });
    return ok(
      conditions
        .map((condition) => {
          const found = search(photos, without(query, condition)).sureCount;
          return { without: condition, photos: found };
        })
        .sort((a, b) => b.photos - a.photos),
    );
  },
  describeQuery: (query) =>
    ok({
      people: [...PEOPLE].filter(([id]) => query.people.includes(id)),
      values: TAGS.filter((tag) => tag.enabled).flatMap((tag) =>
        tag.values
          .filter(({ id }) => query.values.some((ref) => ref.value === id))
          .map(({ id, label }): [number, string] => [id, label]),
      ),
      places: query.places.map((id) => [id, placeName(id)]),
    }),

  getPhoto: (id) => {
    const photo = byId.get(id);
    return photo ? ok(detail(photo)) : fail("notFound");
  },
  showInExplorer: () => ok(null),
  setTagValue: (ids, tag, value) =>
    changed("tags", find(ids), (photo) => {
      const old = photo.answers.get(tag);
      if (value !== null) photo.answers.set(tag, { state: "human", value, probability: null });
      else if (old) photo.answers.set(tag, { ...old, state: "auto", probability: 0.93 });
    }),
  setPerson: (ids, person, present) =>
    changed("people", find(ids), (photo) => {
      if (present === false) photo.people.delete(person);
      else if (!present) photo.people.set(person, "auto");
      else photo.people.set(person, photo.people.has(person) ? "yes" : "faceless");
    }),
  replacePerson: (ids, from, to) => {
    const targets = find(ids).filter((photo) => photo.people.has(from));
    return changed("people", targets, (photo) => {
      photo.people.delete(from);
      photo.people.set(to, "yes");
    });
  },
  describeDates: (ids) => {
    const chosen = find(ids);
    const captured = chosen
      .map(dateOf)
      .filter((date) => date?.source === "capture")
      .map((date) => date?.value ?? "")
      .sort();
    const [first, last] = [captured[0], captured.at(-1)];
    return ok({
      sources: countSources(chosen),
      undated: chosen.filter((p) => !dateOf(p)).length,
      captured: first && last ? { first, last } : null,
    });
  },
  setDates: (ids, value, includeCaptured) => {
    const targets = find(ids).filter((p) => includeCaptured || dateOf(p)?.source !== "capture");
    return changed("dates", targets, (photo) => (photo.human = { value, source: "human" }));
  },
  clearDates: (ids) => {
    const targets = find(ids).filter((p) => p.human);
    return changed("dates", targets, (photo) => (photo.human = null));
  },
  getLastChange: () => ok(last?.change ?? null),
  undo: (change) => {
    if (change !== null && change !== last?.change.id) return fail("stale");
    const undone = undoLast();
    return undone ? ok(undone) : fail("notFound");
  },
};
