/** The tags screen: list, making, trial and applying. */
import type {
  ChangeKind,
  DraftOutcome,
  PhotoId,
  SearchQuery,
  Strictness,
  Tag,
  TagCounts,
  TagDefinition,
  TagId,
  TagValue,
  TrialComparison,
  UnfinishedTag,
  ValueRole,
} from "../bindings";
import { byId, changed, emit, fail, ok, overview, photos, startJob, type Answers } from "./core";
import {
  askedAgain,
  countTags,
  noCounts,
  PEOPLE,
  places,
  randomNumbers,
  search,
  TAGS,
  type Answer,
  type Photo,
} from "./library";
import { scene } from "./scenes";
import { hasModel } from "./setup";

/** Seconds for one photo: the built-in questions together, and one question alone. */
const TOGETHER = 0.97;
const ALONE = 0.81;

let unfinished: UnfinishedTag | null = null;

const findTag = (id: TagId) => TAGS.find((tag) => tag.id === id);
/** From 0 to 1, always the same for the same numbers. */
const chance = (...parts: number[]) =>
  randomNumbers(parts.reduce((sum, part) => Math.imul(sum, 7919) + part, 17))();

// What the model says

/** How often the wording of a tag was changed. */
const rounds = new Map<TagId, number>();
const roundOf = (tag: Tag) => rounds.get(tag.id) ?? 0;

function judge(tag: Tag, photo: Photo): Answer {
  const round = roundOf(tag);
  const screenshot = chance(photo.id, 3) < 0.03;
  if (screenshot && tag.scope === "ordinaryPhotos")
    return { state: "notApplicable", value: null, probability: null };
  const pick = (...parts: number[]) =>
    tag.values[Math.floor(chance(photo.id, tag.id, ...parts) * tag.values.length)];
  const look =
    screenshot && tag.builtin === "kind"
      ? "screenshot"
      : photo.picture.looks[tag.builtin ?? "bicycle"];
  const seen = tag.values.find((value) => value.key === look) ?? pick();
  const better = round > 0 ? 0.6 : 1;
  const wrong = chance(photo.id, tag.id, round, 1) < 0.1 * better;
  const unsure = chance(photo.id, tag.id, 2) < (tag.builtin === "venue" ? 0.34 : 0.07) * better;
  const sure = chance(photo.id, tag.id, 4);
  return {
    state: unsure ? "unsure" : "auto",
    value: (wrong ? pick(round, 5) : seen)?.id ?? null,
    probability: unsure ? 0.45 + sure * 0.24 : 0.88 + sure * 0.11,
  };
}

/** Never touches what a person decided. */
function ask(tag: Tag, asked: Photo[]) {
  const fresh = askedAgain.get(tag.id);
  for (const photo of asked) {
    fresh?.add(photo.id);
    if (photo.answers.get(tag.id)?.state !== "human") photo.answers.set(tag.id, judge(tag, photo));
  }
}

// The trial

let drawn = 0;
function draw() {
  const every = Math.max(1, Math.floor(photos.length / 200));
  return photos.filter((_, i) => i % every === drawn % every).slice(0, 200);
}
let trialPhotos = draw();

type Guesses = Map<PhotoId, Answer>;
/** For the wording that was tried last and the one before. */
const trials = new Map<TagId, { round: number; now: Guesses; before: Guesses | null }>();

function tryOut(tag: Tag) {
  const last = trials.get(tag.id);
  const before = last && last.round !== roundOf(tag) ? last.now : (last?.before ?? null);
  const now = new Map(trialPhotos.map((photo) => [photo.id, judge(tag, photo)]));
  trials.set(tag.id, { round: roundOf(tag), now, before });
  ask(tag, trialPhotos);
}
function tried(tag: Tag) {
  const last = trials.get(tag.id);
  return last?.round === roundOf(tag) ? last : undefined;
}
const isSeparate = (tag: Tag) => tag.builtin === null || tag.edited;
const running = (kind: "trial" | "tags") => overview().jobs.find((job) => job.kind === kind);
const isFinished = () => !["noFolder", "imported"].includes(overview().idle) && !running("trial");

const own = findTag(10);
if (scene.analyzed > 0) {
  // One tag is less sure than the rest, as measured, and one is only in part of the photos.
  for (const photo of photos) {
    const answer = photo.answers.get(6);
    if (answer?.state === "auto" && photo.id % 4 === 0)
      photo.answers.set(6, { ...answer, state: "unsure", probability: 0.55 });
  }
  if (own) own.applied = "selection";
} else if (own) {
  TAGS.splice(TAGS.indexOf(own), 1);
}
if (isFinished()) TAGS.forEach(tryOut);
countTags(photos);

function humanAnswers(tag: Tag) {
  const answers = trialPhotos.map((photo) => [photo.id, photo.answers.get(tag.id)] as const);
  return new Map(answers.flatMap(([id, a]) => (a?.state === "human" ? [[id, a.value]] : [])));
}

/** Photos with another guess than with the question before. */
function changedPhotos(tag: Tag): Set<PhotoId> {
  const { now, before } = tried(tag) ?? {};
  if (!now || !before) return new Set();
  return new Set(
    [...now].flatMap(([id, answer]) => (before.get(id)?.value !== answer.value ? [id] : [])),
  );
}

function compare(tag: Tag): TrialComparison | null {
  const trial = tried(tag);
  if (!trial?.before) return null;
  const { now, before } = trial;
  const human = [...humanAnswers(tag)];
  const unsure = (of: Guesses) => [...of.values()].filter((a) => a.state === "unsure").length;
  const right = (of: Guesses) => human.filter(([id, value]) => of.get(id)?.value === value).length;
  return {
    changed: changedPhotos(tag).size,
    unsureBefore: unsure(before),
    unsureAfter: unsure(now),
    answered: human.length,
    rightBefore: right(before),
    rightAfter: right(now),
  };
}

// Definitions

for (const tag of TAGS) {
  // Like the real ones, most yes/no questions have no criteria.
  if (tag.kind === "yesNo") tag.values.forEach((value) => (value.criterion = ""));
}
const definitionOf = (tag: Tag): TagDefinition => ({
  name: tag.name,
  kind: tag.kind,
  scope: tag.scope,
  question: tag.question,
  values: tag.values.map(({ label, criterion }) => ({ label, criterion })),
});
const originals = new Map(TAGS.map((tag) => [tag.id, definitionOf(tag)]));

function roleOf(label: string): ValueRole {
  if (label === "모르겠음") return "unknown";
  return label === "해당 없음" || label === "없음" ? "none" : "normal";
}

function valuesOf(id: TagId, { kind, values }: TagDefinition): TagValue[] {
  const rows =
    kind === "yesNo"
      ? ["예", "아니오"].map((label, i) => ({ label, criterion: values[i]?.criterion ?? "" }))
      : [...values];
  if (kind === "choice" && rows.every(({ label }) => roleOf(label) === "normal"))
    rows.push({ label: "해당 없음", criterion: "해당 없음" });
  return rows.map(({ label, criterion }, i) => {
    const role = kind === "choice" ? roleOf(label) : i === 0 ? "yes" : "no";
    const key = kind === "choice" ? `v${i}` : String(i === 0);
    return { id: id * 100 + i + 1, key, label, role, criterion, keyword: label };
  });
}

/** The field with a name that another tag or value has. */
function takenField(definition: TagDefinition, self?: Tag): string | null {
  const taken = TAGS.filter((tag) => tag !== self).flatMap((tag) => [
    tag.name,
    ...tag.values.filter((value) => value.role === "normal").map((value) => value.label),
  ]);
  if (taken.includes(definition.name.trim())) return "name";
  const at = definition.values.findIndex(({ label }) => taken.includes(label));
  return definition.kind === "choice" && at >= 0 ? `values.${at}` : null;
}

function show() {
  countTags(photos);
  emit({ type: "libraryChanged" });
}

/** As if the pass score was another one. */
function countWith(tag: Tag, strictness: Strictness): TagCounts {
  const share = { strict: 1.24, normal: 1, loose: 0.7 };
  const factor = share[strictness] / share[tag.strictness];
  const all = tag.counts.auto + tag.counts.unsure;
  const unsure = Math.min(all, Math.round(tag.counts.unsure * factor));
  const toReview = Math.round(tag.counts.toReview * factor);
  return { ...tag.counts, unsure, auto: all - unsure, toReview };
}

/** Photos that were not asked the wording of now. */
function open(tag: Tag, query?: SearchQuery): Photo[] {
  const fresh = askedAgain.get(tag.id);
  const from = query ? search(photos, query).photos.flatMap((id) => byId.get(id) ?? []) : photos;
  return from.filter((photo) => (fresh ? !fresh.has(photo.id) : !photo.answers.has(tag.id)));
}

// Making a tag

function redirect(request: string): DraftOutcome | null {
  const words = request.replace(/사진|모아\s?줘|따로|찾아\s?줘/g, "").trim();
  const to = (to: "placeSearch" | "people" | "dateSearch" | "existingTag", tag?: TagId) => {
    return (change?: Partial<SearchQuery>): DraftOutcome => {
      if (!change) return { type: "redirect", to, photos: 0, query: null, tag: tag ?? null };
      const query: SearchQuery = {
        people: [],
        values: [],
        dates: [],
        dateSources: [],
        places: [],
        accounts: [],
        unsure: "hide",
        ...change,
      };
      const found = search(photos, query).sureCount;
      return { type: "redirect", to, photos: found, query, tag: tag ?? null };
    };
  };
  if (/^제주도?$/.test(words)) {
    const place = places().find(({ name }) => name.startsWith("제주"));
    return to("placeSearch")(scene.places && place ? { places: [place.id] } : undefined);
  }
  const person = [...PEOPLE].find(([, name]) => name === words);
  if (person) return to("people")({ people: [person[0]] });
  if (/^(엄마|아빠|이모)$/.test(words)) return to("people")();
  const year = /^(\d{4})년?$/.exec(words)?.[1];
  if (year) return to("dateSearch")({ dates: [{ type: "range", from: year, to: year }] });
  if (words === "작년") return to("dateSearch")();
  if (/^(강아지|고양이|반려동물)$/.test(words))
    return to("existingTag", 5)({ values: [{ tag: 5, value: 501 }] });
  return null;
}

function draft(request: string): TagDefinition {
  if (request.includes("날씨")) {
    const labels = ["맑음", "흐림", "비나 눈"];
    return {
      name: "날씨",
      kind: "choice",
      scope: "ordinaryPhotos",
      question: "사진 속 날씨는 어떤가?",
      values: labels.map((label) => ({ label, criterion: `${label}인 하늘이 보인다` })),
    };
  }
  const name = request.replace(/\s*(사진|모아).*/, "").slice(0, 20);
  const bicycle = request.includes("자전거");
  return {
    name,
    kind: "yesNo",
    scope: "ordinaryPhotos",
    question: bicycle ? "자전거를 타는 사람이 보이는가?" : `${name} 사진인가?`,
    values: [],
  };
}
const slowly = () => new Promise((done) => setTimeout(done, 1200));

/** One step for undo. */
function changedTag(kind: ChangeKind, tag: Tag, apply: () => void) {
  const before = { ...tag };
  apply();
  const back = () => Object.assign(tag, before);
  return changed(kind, [], () => {}, { count: 1, back, about: tag.name });
}

function reword(tag: Tag, definition: TagDefinition) {
  const { id } = tag;
  const values = valuesOf(id, definition);
  const { name, scope, question } = definition;
  const keeps = values.length === tag.values.length;
  tag.values = keeps
    ? tag.values.map((old, i) => ({
        ...old,
        label: values[i]?.label ?? old.label,
        criterion: values[i]?.criterion ?? "",
      }))
    : values;
  Object.assign(tag, { name, scope, question });
  const isOriginal = JSON.stringify(definitionOf(tag)) === JSON.stringify(originals.get(id));
  tag.edited = tag.builtin !== null && !isOriginal;
  if (tag.builtin && isOriginal) {
    rounds.delete(id);
    askedAgain.delete(id);
    tag.applied = "everything";
    if (trials.size > 0) tryOut(tag);
  } else {
    rounds.set(id, roundOf(tag) + 1);
    askedAgain.set(id, new Set());
    tag.applied = "later";
  }
}

export const tagAnswers: Answers = {
  listTags: () =>
    scene.unread === "library" ? fail("internal") : ok(TAGS.map((tag) => ({ ...tag }))),
  setTagEnabled: (id, enabled) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    return changedTag("tagEnabled", tag, () => (tag.enabled = enabled));
  },
  previewStrictness: (id, strictness) => {
    const tag = findTag(id);
    return tag ? ok({ now: tag.counts, then: countWith(tag, strictness) }) : fail("notFound");
  },
  setStrictness: (id, strictness) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    return changedTag("strictness", tag, () => (tag.strictness = strictness));
  },
  updateTag: (id, definition) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    const field = takenField(definition, tag);
    if (field) return fail("invalidInput", field);
    void changedTag("question", tag, () => reword(tag, definition));
    return ok({ ...tag });
  },
  resetTag: (id) => {
    const [tag, original] = [findTag(id), originals.get(id)];
    if (!tag || !original) return fail("notFound");
    return changedTag("question", tag, () => reword(tag, original));
  },
  getUnfinishedTag: () => ok(unfinished),
  keepUnfinishedTag: (tag) => {
    unfinished = tag;
    return ok(null);
  },
  createTag: (definition) => {
    const field = takenField(definition);
    if (field) return fail("invalidInput", field);
    const id = Math.max(10, ...TAGS.map((tag) => tag.id)) + 1;
    const tag: Tag = {
      ...definition,
      id,
      builtin: null,
      values: valuesOf(id, definition),
      edited: false,
      draft: true,
      enabled: true,
      alwaysOn: false,
      strictness: "normal",
      counts: noCounts(),
      applied: "later",
      appliedTo: [],
    };
    TAGS.push(tag);
    unfinished = null;
    show();
    return ok({ ...tag });
  },
  deleteTag: (id) => {
    const tag = findTag(id);
    if (!tag || tag.builtin) return fail("invalidInput", "tag");
    TAGS.splice(TAGS.indexOf(tag), 1);
    show();
    return ok(null);
  },

  estimateApply: (id, target) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    const query = target.type === "search" ? target.query : undefined;
    // Once its question is edited, a built-in tag is asked about every photo again.
    const all = query ? search(photos, query).photos : photos;
    const left = isSeparate(tag) ? open(tag, query).length : all.length;
    return ok({ photos: left, seconds: trials.size > 0 ? Math.round(left * ALONE) : null });
  },
  applyTags: (ids, target) => {
    const chosen = ids.map(findTag);
    if (!chosen.every((tag) => tag && isSeparate(tag))) return fail("invalidInput", "tags");
    const real = chosen.filter((tag) => tag !== undefined);
    if (!real.every(tried)) return fail("trialRequired");
    const query = target.type === "search" ? target.query : undefined;
    const left = real.map((tag) => ({ tag, photos: open(tag, query) }));
    for (const tag of real) {
      tag.draft = false;
      tag.applied = query ? "selection" : "everything";
      tag.appliedTo = query ? [query, ...tag.appliedTo] : [];
    }
    emit({ type: "libraryChanged" });
    const count = left.reduce((sum, { photos }) => sum + photos.length, 0);
    // The real app puts them behind the running analysis; here they are just left out.
    if (!running("tags") && count > 0) {
      const done = () => {
        for (const { tag, photos } of left) ask(tag, photos);
        show();
      };
      void startJob("tags", count, { done });
    }
    return ok(null);
  },
  confirmTags: (ids) => {
    const chosen = ids.map(findTag);
    if (!chosen.every((tag) => tag && isSeparate(tag))) return fail("invalidInput", "tags");
    for (const tag of chosen) if (tag) tag.draft = false;
    emit({ type: "libraryChanged" });
    return ok(null);
  },

  draftTag: async (request, insist) => {
    const elsewhere = insist ? null : redirect(request);
    if (elsewhere) return ok(elsewhere);
    if (!hasModel("draftModel")) return fail("modelMissing");
    await slowly();
    if (request.includes("실패")) return fail("modelFailed");
    return ok({ type: "draft" as const, definition: draft(request) });
  },
  listTagQuestions: (id) => {
    const tag = findTag(id);
    const trial = tag && tried(tag);
    if (!trial) return fail("trialRequired");
    const human = humanAnswers(tag);
    const unsure = [...trial.now].filter(([p, a]) => a.state === "unsure" && !human.has(p));
    unsure.sort(([, a], [, b]) => (b.probability ?? 0) - (a.probability ?? 0));
    return ok(unsure.slice(0, 10).map(([photo, { value }]) => ({ photo, guess: value ?? 0 })));
  },
  answerTagQuestion: (id, { photo, guess }, answer) => {
    const tag = findTag(id);
    const answers = byId.get(photo)?.answers;
    if (!tag || !answers) return fail("notFound");
    const other = tag.kind === "yesNo" ? tag.values.find(({ id }) => id !== guess) : undefined;
    const value = answer === "right" ? guess : answer === "wrong" ? other?.id : undefined;
    if (value !== undefined) answers.set(id, { state: "human", value, probability: null });
    show();
    return ok(null);
  },
  suggestRevision: async (id) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    await slowly();
    const definition = definitionOf(tag);
    if (tag.kind === "choice")
      return ok({ ...definition, question: `${tag.question} 배경까지 보고 고른다` });
    return ok({
      ...definition,
      question: tag.question.replace("보이는가?", "주인공인가?"),
      values: [
        { label: "예", criterion: "크게 나온다. 끌고 가는 모습도 맞다" },
        { label: "아니오", criterion: "배경에 작게 보이거나 세워 두기만 했다" },
      ],
    });
  },

  getTrial: () => {
    const tags = TAGS.flatMap((tag) => {
      const trial = tried(tag);
      if (!trial || !tag.enabled) return [];
      const human = humanAnswers(tag);
      const isUseful = ({ value }: Answer) => {
        const role = tag.values.find((candidate) => candidate.id === value)?.role;
        return role !== "none" && role !== "unknown";
      };
      const unsure = [...trial.now].filter(([, answer]) => answer.state === "unsure");
      const open = unsure.filter(([photo]) => !human.has(photo));
      const share = unsure.filter(([, a]) => isUseful(a)).length / trialPhotos.length;
      const toReview = open.filter(([, answer]) => isUseful(answer)).length;
      return {
        tag: tag.id,
        toReview,
        notWorthReviewing: open.filter(([, answer]) => !isUseful(answer)).length,
        expectedReviews: toReview + Math.round(share * (photos.length - trialPhotos.length)),
        warn: share > 0.2,
      };
    });
    const isDone = overview().idle === "allDone";
    const remaining = isDone ? 0 : photos.filter((photo) => !photo.answers.has(1)).length;
    return ok({
      photos: trialPhotos.length,
      finished: isFinished(),
      tags: tags.sort((a, b) => b.expectedReviews - a.expectedReviews),
      remaining,
      seconds:
        isFinished() || (running("trial")?.done ?? 0) >= 20
          ? Math.round(remaining * TOGETHER)
          : null,
    });
  },
  getTrialResult: (id) => {
    const tag = findTag(id);
    if (!tag) return fail("notFound");
    const through = running("trial")?.done ?? 0;
    const changed = changedPhotos(tag);
    return ok({
      photos: trialPhotos.map((photo, i) => {
        const answer = photo.answers.get(id) ?? (i < through ? judge(tag, photo) : undefined);
        const { state = "notAnalyzed", value = null } = answer ?? {};
        return { photo: photo.id, state, value, changed: changed.has(photo.id) };
      }),
      comparison: compare(tag),
    });
  },
  startTrial: (id) => {
    const tag = id === null ? undefined : findTag(id);
    if (!hasModel("decisionModel")) return fail("modelMissing");
    return startJob("trial", trialPhotos.length, {
      idle: overview().idle === "allDone" ? "allDone" : "trialDone",
      done: () => {
        if (tag && isSeparate(tag)) tryOut(tag);
        else TAGS.filter((each) => !isSeparate(each)).forEach(tryOut);
        show();
      },
    });
  },
  redrawTrial: () => {
    drawn++;
    trialPhotos = draw();
    trials.clear();
    return ok(null);
  },
  startFullRun: () => {
    if (!isFinished()) return fail("trialRequired");
    const left = photos.filter((photo) => !photo.answers.has(1));
    if (running("tags") || left.length === 0) return ok(99);
    const done = () => {
      for (const tag of TAGS) if (tag.applied === "everything") ask(tag, open(tag));
      show();
    };
    return startJob("tags", left.length, { idle: "allDone", done });
  },
};
