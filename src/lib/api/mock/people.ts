/** The people screen, and naming faces elsewhere. */
import type {
  ChangeKind,
  ClusterCard,
  ClusterId,
  DateSpan,
  FaceId,
  FaceQuestion,
  Group,
  PairSide,
  FaceStage,
  PersonId,
  SeenGroup,
} from "../bindings";
import { byId, changed, emit, fail, ok, photos, startJob, type Answers } from "./core";
import { dateOf, PEOPLE, type Photo } from "./library";
import { jobScene, scene } from "./scenes";
import { askAboutFacesAgain, mayLookForFaces, onlyNewBackup } from "./settings";

/** Groups of faces without a name. Faces of named people follow from `photo.people`. */
let clusters = new Map<ClusterId, FaceId[]>();
const names = PEOPLE;
let nextId = 1000;
/** Groups whose question was answered. */
let asked = new Set<ClusterId>();
/** "다른 사람이에요", as "face:person". */
let notPerson = new Set<string>();
/** As if the database had been damaged once. */
let keptDamaged = true;
let stage: FaceStage =
  scene.faces === "off"
    ? "off"
    : scene.analyzed === 0
      ? "notStarted"
      : jobScene.kind === "faces"
        ? "running"
        : "done";

const photoOf = (face: FaceId) => byId.get(Math.floor(face / 10)) as Photo;
/** Like the detail view: the first faces belong to the people of the photo, in order. */
const known = (photo: Photo) => [
  ...[...photo.people].filter(([, state]) => state === "auto" || state === "yes").map(([id]) => id),
  ...faceless(photo),
];
export const faceless = (photo: Photo) =>
  [...photo.people].filter(([, state]) => state === "faceless").map(([id]) => id);

/** Face and person of "이 얼굴이 민준인가요?". */
export function faceQuestion(photo: Photo): FaceQuestion | null {
  const [person, ...others] = faceless(photo);
  const named = known(photo).length - faceless(photo).length;
  if (!person || others.length > 0 || photo.picture.faces.length !== named + 1) return null;
  const face = photo.id * 10 + named;
  return notPerson.has(`${face}:${person}`) ? null : { face, person };
}

function group() {
  const strangers = photos.flatMap((photo) =>
    photo.picture.faces.slice(known(photo).length).map((_, i) => {
      return photo.id * 10 + known(photo).length + i;
    }),
  );
  let at = 0;
  for (let i = 0; i < 91; i++) {
    const size = i < 27 ? Math.round(286 / (1 + i * 0.35)) : 1 + (i % 2);
    const faces = strangers.slice(at, at + size);
    if (faces.length > 0) clusters.set(100 + i, faces);
    at += size;
  }
}

export const clusterOf = (face: FaceId): ClusterId | null =>
  [...clusters].find(([, faces]) => faces.includes(face))?.[0] ?? null;

function facesOf(group: Group): FaceId[] {
  if (group.type === "cluster") return clusters.get(group.id) ?? [];
  return photos.flatMap((photo) => {
    const index = known(photo).indexOf(group.id);
    return index >= 0 && index < photo.picture.faces.length ? [photo.id * 10 + index] : [];
  });
}

if (scene.analyzed > 0 && !scene.faces) group();

/** All faces that were on the screen are still in the group. */
function isSeen({ group, faces }: SeenGroup) {
  const now = new Set(facesOf(group));
  return faces.every((face) => now.has(face)) && (group.type === "person" || faces.length > 0);
}

const newId = () => Math.max(0, ...names.keys()) + 1;

/** Changes people and groups together, so that one undo takes back both. */
function regroup(
  kind: ChangeKind,
  count: number,
  touched: Photo[],
  apply: () => void,
  about?: string,
) {
  const before = { clusters: new Map(clusters), names: new Map(names), asked, notPerson };
  let applied = false;
  const once = () => {
    if (!applied) apply();
    applied = true;
  };
  const change = changed(kind, touched, once, {
    count,
    about,
    back: () => {
      ({ clusters, asked, notPerson } = before);
      names.clear();
      before.names.forEach((name, id) => names.set(id, name));
    },
  });
  // A new or another name alone touches no photo.
  once();
  return change;
}

/** Moves faces out of wherever they are, to a person or a new group. */
function move(faces: FaceId[], person: PersonId | null, from?: Group) {
  const moved = new Set(faces);
  clusters = new Map(
    [...clusters]
      .map(([id, some]): [ClusterId, FaceId[]] => [id, some.filter((face) => !moved.has(face))])
      .filter(([, some]) => some.length > 0),
  );
  for (const face of faces) {
    const photo = photoOf(face);
    const old = from?.type === "person" ? from.id : known(photo)[face % 10];
    if (old !== undefined && photo.people.get(old) !== "faceless") photo.people.delete(old);
    if (person === null) continue;
    photo.people.delete(person);
    photo.people.set(person, "yes");
  }
  if (person === null) clusters.set(nextId++, faces);
}

const card = ([id, faces]: [ClusterId, FaceId[]]): ClusterCard => ({
  id,
  photos: faces.length,
  cover: faces[0] ?? 0,
});

const questions = () => [...clusters].filter(([id]) => id < 112 && !asked.has(id));

function span(faces: FaceId[]): DateSpan | null {
  const dates = faces.flatMap((face) => dateOf(photoOf(face)) ?? []);
  const source = (["human", "capture", "fileName", "post"] as const).find((name) =>
    dates.some((date) => date.source === name),
  );
  const values = dates.filter((date) => date.source === source).map((d) => d.value.slice(0, 7));
  values.sort();
  const [from, to] = [values[0], values.at(-1)];
  return source && from && to ? { from: { value: from, source }, to } : null;
}

const cards = () => [...clusters].map(card).sort((a, b) => b.photos - a.photos);
/** Groups come while the search still goes on. */
const shows = () => stage === "done" || !!jobScene.groups;
const unnamed = () => (shows() ? cards().filter((c) => c.photos >= 3) : []);
export const countPeopleToDo = () => unnamed().length + (shows() ? questions().length : 0);

export const peopleAnswers: Answers = {
  getPeople: () => {
    const counts = new Map<PersonId, { photos: number; cover: FaceId | null }>();
    for (const photo of photos) {
      known(photo).forEach((id, index) => {
        const entry = counts.get(id) ?? { photos: 0, cover: null };
        entry.photos++;
        if (index < photo.picture.faces.length) entry.cover ??= photo.id * 10 + index;
        counts.set(id, entry);
      });
    }
    const people = [...names].map(([id, name]) => ({
      id,
      name,
      ...(counts.get(id) ?? { photos: 0, cover: null }),
    }));
    return ok({
      stage,
      people: shows() && !scene.faces ? people.sort((a, b) => b.photos - a.photos) : [],
      unnamed: unnamed(),
      hidden: shows() ? cards().filter((c) => c.photos < 3) : [],
      questions: shows() ? questions().length : 0,
    });
  },
  deleteFaces: (namesToo) => {
    clusters = new Map();
    asked = new Set();
    stage = "notStarted";
    askAboutFacesAgain();
    if (namesToo) names.clear();
    for (const photo of photos) {
      const byHand = [...photo.people].filter(([, state]) => !["auto", "unsure"].includes(state));
      photo.people = new Map(namesToo ? [] : byHand.map(([id]) => [id, "faceless"]));
    }
    onlyNewBackup();
    keptDamaged = false;
    emit({ type: "libraryChanged" });
    return ok([]);
  },
  hasDamagedDatabase: () => ok(keptDamaged),
  startFaces: () => {
    if (!mayLookForFaces()) return fail("invalidInput", "facesEnabled");
    stage = "running";
    return startJob("faces", 40, {
      done: () => {
        stage = "done";
        if (clusters.size === 0 && !scene.faces) group();
        emit({ type: "libraryChanged" });
      },
    });
  },
  getGroup: (group) => {
    const name = group.type === "person" ? (names.get(group.id) ?? null) : null;
    if (group.type === "person" ? name === null : !clusters.has(group.id)) return fail("notFound");
    const shown =
      group.type === "person"
        ? photos.filter((photo) => known(photo).includes(group.id)).length
        : new Set(facesOf(group).map(photoOf)).size;
    return ok({
      name,
      photos: shown,
      faces: facesOf(group)
        .map((face) => ({ face, photo: photoOf(face).id, date: dateOf(photoOf(face)) }))
        .sort((a, b) => (b.date?.value ?? "").localeCompare(a.date?.value ?? "")),
    });
  },
  nameGroup: async (seen, name) => {
    if (!isSeen(seen)) return fail("stale");
    const { group } = seen;
    const taken = [...names].find(([id, other]) => {
      return other === name && !(group.type === "person" && group.id === id);
    });
    if (taken) return ok({ type: "taken", by: taken[0] });
    const person = group.type === "person" ? group.id : newId();
    const faces = group.type === "cluster" ? facesOf(group) : [];
    const count = names.get(person) === name ? 0 : 1;
    const apply = () => {
      names.set(person, name);
      if (faces.length > 0) move(faces, person);
    };
    const named = await regroup("name", count, [...new Set(faces.map(photoOf))], apply, name);
    return ok({ type: "named", person, change: named.data });
  },
  removeName: (id) => {
    const faces = facesOf({ type: "person", id });
    names.delete(id);
    if (faces.length > 0) move(faces, null, { type: "person", id });
    for (const photo of photos) photo.people.delete(id);
    return ok(null);
  },
  createPerson: (name) => {
    if ([...names.values()].includes(name)) return fail("invalidInput", "name");
    const id = newId();
    void regroup("newPerson", 1, [], () => names.set(id, name), name);
    return ok(id);
  },
  mergeGroups: (seen, keep) => {
    if (!seen.every(isSeen)) return fail("stale");
    const groups = seen.map(({ group }) => group);
    const people = groups.flatMap((group) => (group.type === "person" ? [group.id] : []));
    const target = keep ?? people[0] ?? null;
    const faces = groups.flatMap(facesOf);
    const touched = photos.filter((p) => people.some((id) => p.people.has(id)));
    const all = [...new Set([...touched, ...faces.map(photoOf)])];
    return regroup("merge", groups.length, all, () => {
      move(
        groups
          .filter((group) => target === null || group.type === "cluster")
          .flatMap((group) => facesOf(group)),
        target,
      );
      if (target === null) return;
      for (const id of people.filter((other) => other !== target)) {
        for (const photo of touched) {
          if (photo.people.delete(id)) photo.people.set(target, "yes");
        }
        names.delete(id);
      }
    });
  },
  moveFaces: (faces, from, target) => {
    if (from && !isSeen({ group: from, faces })) return fail("stale");
    const touched = [...new Set(faces.map(photoOf))];
    return regroup("split", faces.length, touched, () => {
      let person = target.type === "person" ? target.id : null;
      if (target.type === "newPerson") {
        person = newId();
        names.set(person, target.name);
      }
      move(faces, person);
    });
  },
  nextPairQuestion: () => {
    const [found] = questions();
    const [person] = [...names].filter(([id]) => facesOf({ type: "person", id }).length > 0);
    if (!found || !person) return ok(null);
    const side = (cluster: ClusterId, name: string | null, faces: FaceId[]): PairSide => ({
      cluster,
      name,
      photos: faces.length,
      faces: faces.slice(0, 4),
      dates: span(faces),
    });
    const sides: [PairSide, PairSide] = [
      side(1, person[1], facesOf({ type: "person", id: person[0] })),
      side(found[0], null, found[1]),
    ];
    const strong = sides.every((s) => s.dates && s.dates.from.source !== "post");
    return ok({ sides, yearsApart: strong && found[0] % 2 === 0 ? 3 : null });
  },
  answerPairQuestion: ([, { group }], answer) => {
    const cluster = group.id;
    if (!questions().some(([id]) => id === cluster)) return fail("stale");
    const faces = clusters.get(cluster) ?? [];
    const [person] = names.keys();
    const outcome = regroup("pairAnswer", 1, faces.map(photoOf), () => {
      if (answer === "same" && person !== undefined) move(faces, person);
    });
    asked = new Set([...asked, cluster]);
    return outcome;
  },
  answerFaceQuestion: ({ face, person }, isSame) => {
    const photo = photoOf(face);
    const open = faceQuestion(photo);
    if (open?.face !== face || open.person !== person) return fail("stale");
    return regroup("pairAnswer", 1, [photo], () => {
      if (isSame) move([face], person);
      else notPerson = new Set([...notPerson, `${face}:${person}`]);
    });
  },
};
