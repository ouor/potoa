/** The review screen. */
import type {
  PhotoId,
  ReviewGroup,
  ReviewList,
  ReviewSubmission,
  TagId,
  ValueId,
} from "../bindings";
import { byId, changed, fail, last, ok, photos, undoLast, type Answers } from "./core";
import { TAGS, type Photo } from "./library";

/** Put on hold, as "photo:tag". */
let held = new Set<string>();
/** Up to 30 automatic answers of each tag, drawn once. */
const samples = new Map<TagId, Set<PhotoId>>();
let counted = new Map<TagId, { checked: number; wrong: number }>();
let undone: ReviewSubmission | null = null;

const key = (photo: PhotoId, tag: TagId) => `${photo}:${tag}`;

function sampleOf(tag: TagId): Set<PhotoId> {
  let sample = samples.get(tag);
  if (!sample) {
    const auto = photos.filter((p) => p.answers.get(tag)?.state === "auto");
    const step = Math.max(1, Math.floor(auto.length / 30));
    sample = new Set(
      auto
        .filter((_, i) => i % step === 0)
        .slice(0, 30)
        .map((p) => p.id),
    );
    samples.set(tag, sample);
  }
  return sample;
}

function listOf(photo: Photo, tag: TagId): ReviewList | null {
  const answer = photo.answers.get(tag);
  if (answer?.state === "auto") return sampleOf(tag).has(photo.id) ? "sample" : null;
  if (answer?.state !== "unsure") return null;
  if (held.has(key(photo.id, tag))) return "held";
  const role = TAGS.find((t) => t.id === tag)?.values.find((v) => v.id === answer.value)?.role;
  return role === "none" || role === "unknown" ? "notWorthReviewing" : "unsure";
}

/** What is left to review in these photos (PRD REV-10). */
export function toReview(some: Photo[]) {
  const tags = TAGS.filter((tag) => tag.enabled);
  const counts = some.map((p) => tags.filter((tag) => listOf(p, tag.id) === "unsure").length);
  return {
    tags: counts.reduce((sum, count) => sum + count, 0),
    photos: counts.filter((count) => count > 0).length,
  };
}

const inGroup = (list: ReviewList, tag: TagId, value: ValueId) =>
  photos.filter((p) => p.answers.get(tag)?.value === value && listOf(p, tag) === list);

function allGroups(): ReviewGroup[] {
  const groups = new Map<string, ReviewGroup>();
  for (const tag of TAGS.filter((t) => t.enabled)) {
    for (const photo of photos) {
      const list = listOf(photo, tag.id);
      const value = photo.answers.get(tag.id)?.value;
      if (!list || typeof value !== "number") continue;
      const name = `${list}:${value}`;
      const group = groups.get(name) ?? { list, tag: tag.id, value, photos: 0, preview: [] };
      group.photos++;
      if (group.preview.length < 4) group.preview.push(photo.id);
      groups.set(name, group);
    }
  }
  return [...groups.values()];
}

export const reviewAnswers: Answers = {
  listReviewGroups: () => ok(allGroups()),
  getReviewPage: (list, tag, value, size) => {
    const found = inGroup(list, tag, value);
    return ok({ photos: found.slice(0, size).map((p) => p.id), remaining: found.length });
  },
  submitReview: (submission) => {
    const { list, tag, value } = submission;
    // Photos that left the list meanwhile are not touched.
    const listed = new Set(inGroup(list, tag, value).map((photo) => photo.id));
    const shown = submission.shown.filter((photo) => listed.has(photo));
    const wrong = submission.wrong.filter(({ photo }) => shown.includes(photo));
    const before = { held, counted, sample: new Set(samples.get(tag)) };
    held = new Set(held);
    counted = new Map(counted);
    const marks = new Map(wrong.map((entry) => [entry.photo, entry.value ?? null]));
    for (const photo of shown) {
      const waits = list === "held" ? !marks.has(photo) : marks.get(photo) === null;
      if (waits) held.add(key(photo, tag));
      else held.delete(key(photo, tag));
    }
    let sample = null;
    if (list === "sample") {
      const { checked, wrong: old } = counted.get(tag) ?? { checked: 0, wrong: 0 };
      const now = { checked: checked + shown.length, wrong: old + wrong.length };
      counted.set(tag, now);
      shown.forEach((photo) => samples.get(tag)?.delete(photo));
      if (samples.get(tag)?.size === 0) sample = { ...now, warn: now.wrong >= 3 };
    }
    if (shown.length === 0) return ok({ remaining: listed.size, sample });
    const targets = shown.flatMap((id) => byId.get(id) ?? []);
    void changed(
      "review",
      targets,
      (photo) => {
        const right = marks.has(photo.id) ? marks.get(photo.id) : list === "held" ? null : value;
        const old = photo.answers.get(tag);
        if (typeof right === "number") {
          photo.answers.set(tag, { state: "human", value: right, probability: null });
        } else if (old) photo.answers.set(tag, { ...old, state: "unsure" });
      },
      {
        back: () => {
          ({ held, counted } = before);
          samples.set(tag, before.sample);
          undone = submission;
        },
      },
    );
    return ok({ remaining: inGroup(list, tag, value).length, sample });
  },
  undoReview: () => {
    if (last?.change.kind !== "review") return fail("stale");
    undoLast();
    return undone ? ok(undone) : fail("stale");
  },
};
