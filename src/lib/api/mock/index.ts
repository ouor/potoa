/**
 * Made-up answers for building screens without Rust: `pnpm dev:mock` in a browser.
 * Never part of a build. Commands missing here answer `notImplemented`, like the real
 * ones; add those your screen needs. Types come from the bindings, so a changed contract
 * breaks `pnpm check` and not the app.
 */
import type {
  AppError,
  AppEvent,
  Change,
  ChangeKind,
  Condition,
  ErrorCode,
  Folder,
  Job,
  JobsOverview,
  PhotoDetail,
  PhotoId,
  SearchQuery,
  Settings,
  Suggestion,
  commands as real,
} from "../bindings";
import {
  accounts,
  countSources,
  countTags,
  dateOf,
  faceCrop,
  makePhotos,
  PEOPLE,
  placeName,
  places,
  search,
  TAGS,
  type Photo,
} from "./library";
import { delay, jobScene, scene, sceneName, showScenePanel, themeName } from "./scenes";

type Commands = typeof real;

const wait = () => new Promise((done) => setTimeout(done, delay));
const ok = async <T>(data: T) => {
  await wait();
  return { status: "ok" as const, data };
};
const fail = async (code: ErrorCode, field: string | null = null) => {
  await wait();
  const error: AppError = { code, detail: "mock", field };
  return { status: "error" as const, error };
};

const photos = makePhotos(scene);
const byId = new Map(photos.map((photo) => [photo.id, photo]));
countTags(photos);
const find = (ids: PhotoId[]) => ids.flatMap((id) => byId.get(id) ?? []);

// Events

const listeners = new Set<(event: AppEvent) => void>();
const emit = (event: AppEvent) => listeners.forEach((listener) => listener(event));

export function onMockEvent(listener: (event: AppEvent) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

// Jobs

const totals = {
  import: null,
  trial: 200,
  tags: 14_812,
  faces: 14_812,
  save: 11_377,
  restore: 11_354,
};
let job: Job | null = jobScene.kind
  ? {
      id: 1,
      kind: jobScene.kind,
      status: jobScene.status ?? "running",
      done: { import: 9_120, trial: 86, tags: 4_318, faces: 9_204, save: 4_210, restore: 2_044 }[
        jobScene.kind
      ],
      total: totals[jobScene.kind],
      secondsLeft: jobScene.unmeasured || jobScene.counting ? null : 10_200,
      problem: jobScene.problem ?? null,
      position: { type: "undated" },
    }
  : null;
if (photos.length === 0) job = null;

const overview = (): JobsOverview => ({
  jobs: job ? [{ ...job }] : [],
  idle: sceneName === "nofolder" ? "noFolder" : (jobScene.idle ?? "trialDone"),
  photos: photos.length,
});

setInterval(() => {
  if (job?.status !== "running") return;
  job.done += job.kind === "import" ? 37 : 1;
  if (job.secondsLeft) job.secondsLeft -= 1;
  if (job.done === job.total) job = null;
  emit({ type: "jobs", overview: overview() });
}, 1000);

function setJob(change: Partial<Job>) {
  if (job) Object.assign(job, change);
  emit({ type: "jobs", overview: overview() });
  return ok(null);
}

// Changes, one step back

let last: { change: Change; back: () => void } | null = null;

function changed(kind: ChangeKind, targets: Photo[], apply: (photo: Photo) => void) {
  const before = targets.map((p) => ({
    photo: p,
    human: p.human,
    answers: new Map(p.answers),
    people: new Map(p.people),
  }));
  targets.forEach(apply);
  countTags(photos);
  const change: Change = { kind, count: targets.length };
  last = {
    change,
    back: () => {
      for (const { photo, ...old } of before) Object.assign(photo, old);
      countTags(photos);
    },
  };
  emit({ type: "libraryChanged" });
  return ok(change);
}

// Search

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
  return [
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
  ]
    .flatMap((group) => group.filter((s) => s.photos > 0 || text !== "").slice(0, 5))
    .slice(0, text === "" ? 15 : 12);
}

function detail(photo: Photo): PhotoDetail {
  const people = [...photo.people].filter(([, state]) => state !== "unsure");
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
      cluster: 100 + i,
      person: people[i]?.[0] ?? null,
      area,
    })),
    people: people.map(([id, state]) => ({
      id,
      name: PEOPLE.get(id) ?? "",
      confirmed: state === "yes",
    })),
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

let settings: Settings = {
  theme: themeName === "light" || themeName === "dark" ? themeName : "system",
  facesEnabled: true,
  setupStep: null,
  dismissed: [],
};

let folders: Folder[] = [
  {
    id: 1,
    path: "D:\\가족사진",
    connected: true,
    photos: Math.round(photos.length * 0.9),
    missing: 0,
    cloudOnly: 0,
    skipped: [
      { extension: "mp4", files: 12 },
      { extension: "pdf", files: 3 },
    ],
  },
  {
    id: 2,
    path: "E:\\예전 사진",
    connected: !scene.disconnected,
    photos: Math.round(photos.length * 0.1),
    missing: 0,
    cloudOnly: 0,
    skipped: [],
  },
];
if (sceneName === "nofolder") folders = [];
if (sceneName === "nophotos") folders = folders.slice(0, 1);

const answers: Partial<Commands> = {
  getAppVersion: () => Promise.resolve("0.0.0-mock"),
  getSettings: () => ok(settings),
  updateSettings: (next) => {
    settings = next;
    return ok(null);
  },

  listFolders: () => ok(folders),
  chooseFolder: () => fail("notImplemented"),
  rescan: () => ok(null),
  getLibrarySummary: () =>
    ok({
      photos: photos.length,
      dates: countSources(photos),
      undated: photos.filter((p) => !dateOf(p)).length,
      withPlace: photos.filter((p) => p.place.length > 0).length,
      newPhotos: scene.newPhotos ?? 0,
      editQuestions: scene.editQuestions ?? 0,
    }),
  startNewPhotos: () => {
    scene.newPhotos = 0;
    emit({ type: "libraryChanged" });
    return ok(2);
  },

  getJobs: () => ok(overview()),
  pauseJob: () => {
    setTimeout(() => void setJob({ status: "paused" }), 1500);
    return setJob({ status: "pausing" });
  },
  resumeJob: () => setJob({ status: "running", problem: null }),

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
      people: query.people.map((id) => [id, PEOPLE.get(id) ?? ""]),
      values: [],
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
      else photo.people.set(person, present ? "yes" : "auto");
    }),
  moveFaces: (faces, target) => {
    if (target.type !== "person") return fail("notImplemented");
    const ids = faces.map((face) => Math.floor(face / 10));
    return changed("people", find(ids), (photo) => photo.people.set(target.id, "yes"));
  },
  createPerson: (name) => {
    if ([...PEOPLE.values()].includes(name)) return fail("invalidInput", "name");
    const id = PEOPLE.size + 1;
    PEOPLE.set(id, name);
    return ok(id);
  },
  describeDates: (ids) => {
    const chosen = find(ids);
    return ok({
      sources: countSources(chosen),
      undated: chosen.filter((p) => !dateOf(p)).length,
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
  undo: () => {
    if (!last) return fail("notFound");
    const { change, back } = last;
    back();
    last = null;
    emit({ type: "libraryChanged" });
    return ok(change);
  },

  listTags: () => ok(TAGS.map((tag) => ({ ...tag }))),
  listReviewGroups: () =>
    ok(
      TAGS.filter((tag) => tag.enabled).flatMap((tag) =>
        tag.values.flatMap((value) => {
          const found = photos.filter((p) => {
            const answer = p.answers.get(tag.id);
            return answer?.state === "unsure" && answer.value === value.id;
          });
          if (found.length === 0) return [];
          const worth = value.role !== "none" && value.role !== "unknown";
          return {
            list: worth ? ("unsure" as const) : ("notWorthReviewing" as const),
            tag: tag.id,
            value: value.id,
            photos: found.length,
            preview: found.slice(0, 4).map((p) => p.id),
          };
        }),
      ),
    ),
  getPeople: () => {
    const inPhotos = (id: number) => photos.filter((p) => p.people.has(id));
    const people = [...PEOPLE].map(([id, name]) => {
      const found = inPhotos(id);
      const cover = found.find((p) => p.picture.faces.length > 0);
      return { id, name, photos: found.length, cover: cover ? cover.id * 10 : null };
    });
    const strangers = photos.filter((p) => p.picture.faces.length > 0).slice(0, 27);
    return ok({
      stage: scene.analyzed > 0 ? "done" : "notStarted",
      people: people.sort((a, b) => b.photos - a.photos),
      unnamed: strangers.map((p, i) => ({ id: 200 + i, photos: 80 - i * 2, cover: p.id * 10 })),
      hidden: [],
      questions: strangers.length > 0 ? 4 : 0,
    });
  },
};

export const mockCommands = new Proxy(answers, {
  get: (known, name: string) => known[name as keyof Commands] ?? (() => fail("notImplemented")),
}) as Commands;

/** Face ids are the photo id times ten plus the number of the face. */
export function mockPictureUrl(kind: "tile" | "full" | "face", id: number): string {
  const photo = byId.get(kind === "face" ? Math.floor(id / 10) : id);
  if (!photo || photo.id % 997 === 0) return "/mock-picture/missing";
  const crop = kind === "face" ? `?crop=${faceCrop(photo, id % 10)}` : `?photo=${id}`;
  return `/mock-picture/${photo.picture.name}${crop}`;
}

if (import.meta.env.MODE === "mock" && !import.meta.env.VITEST) showScenePanel();
