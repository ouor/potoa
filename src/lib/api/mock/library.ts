/**
 * A made-up library of 15,012 photos, and just enough of the rules to search it. The real
 * rules live in `crates/core`; do not take these as a reference.
 */
import type {
  DateCondition,
  DateSource,
  FaceArea,
  PersonId,
  PhotoDate,
  PhotoId,
  SearchQuery,
  SearchResult,
  Doubt,
  Section,
  SourceCount,
  Tag,
  TagCounts,
  TagState,
  TagValue,
  ValueId,
  ValueRole,
} from "../bindings";
import pictures from "./pictures.json";
import type { LibraryScene } from "./scenes";

type Picture = {
  name: string;
  width: number;
  height: number;
  /** The key of the value each built-in tag should get. */
  looks: Record<string, string>;
  faces: FaceArea[];
};

const PICTURES: Picture[] = pictures.map((row) => {
  const [name, width, height, people, food, pet, venue, faces] = row as unknown as [
    string,
    number,
    number,
    string,
    number,
    number,
    string,
    [number, number, number, number][],
  ];
  const inside = venue === "home" || venue === "restaurant";
  return {
    name,
    width,
    height,
    looks: {
      kind: "photo",
      people,
      place: inside ? "indoor" : "outdoor",
      food: String(food === 1),
      pet: String(pet === 1),
      venue,
      selfie: "false",
      event: "none",
      poor: "false",
      bicycle: String(venue === "city"),
    },
    faces: faces.map(([left, top, width, height]) => ({ left, top, width, height })),
  };
});

export type Answer = { state: TagState; value: ValueId | null; probability: number | null };

export type Photo = {
  id: PhotoId;
  picture: Picture;
  automatic: PhotoDate | null;
  human: PhotoDate | null;
  folder: string;
  file: string;
  copy: string | null;
  account: string | null;
  place: string[];
  answers: Map<number, Answer>;
  /** "faceless": put in by hand, and none of the faces is theirs yet. */
  people: Map<PersonId, "auto" | "unsure" | "yes" | "faceless">;
};

/** The same numbers on every start (mulberry32). */
export function randomNumbers(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
  };
}

export const noCounts = (): TagCounts => ({
  auto: 0,
  unsure: 0,
  confirmed: 0,
  notApplicable: 0,
  failed: 0,
  notAnalyzed: 0,
  toReview: 0,
  outdated: 0,
});

type ValueRow = [key: string, label: string, role?: ValueRole, criterion?: string];

const yesNo: ValueRow[] = [
  ["true", "예", "yes"],
  ["false", "아니오", "no"],
];

function tag(
  id: number,
  key: string | null,
  name: string,
  enabled: boolean,
  question: string,
  rows: ValueRow[],
): Tag {
  const values = rows.map(([key, label, role = "normal", criterion = label], index): TagValue => ({
    id: id * 100 + index + 1,
    key,
    label,
    role,
    criterion,
    keyword: role === "normal" ? label : role === "yes" ? name : null,
  }));
  return {
    id,
    builtin: key,
    name,
    kind: rows === yesNo ? "yesNo" : "choice",
    scope: key === "kind" ? "everything" : "ordinaryPhotos",
    values,
    question,
    edited: false,
    draft: false,
    enabled,
    alwaysOn: key === "kind",
    strictness: "normal",
    counts: noCounts(),
    applied: key ? "everything" : "later",
    appliedTo: [],
  };
}

export const TAGS: Tag[] = [
  tag(1, "kind", "사진 종류", true, "이 이미지는 어떤 종류인가?", [
    ["photo", "일반 사진", "normal", "카메라로 찍은 일반 사진"],
    ["screenshot", "스크린샷", "normal", "휴대폰이나 컴퓨터 화면 캡처"],
    ["document", "문서·영수증", "normal", "문서나 영수증을 찍거나 스캔한 것"],
  ]),
  tag(2, "people", "사람 수", true, "사진에 보이는 사람은 몇 명인가?", [
    ["0", "없음", "none", "사람이 없음"],
    ["1", "1명", "normal", "한 명"],
    ["2", "2명", "normal", "두 명"],
    ["many", "여러 명", "normal", "세 명 이상"],
  ]),
  tag(3, "place", "실내·실외", true, "사진을 찍은 곳은 실내인가 실외인가?", [
    ["indoor", "실내"],
    ["outdoor", "실외"],
    ["unknown", "모르겠음", "unknown"],
  ]),
  tag(4, "food", "음식", true, "음식이 보이는가?", yesNo),
  tag(5, "pet", "반려동물", false, "개나 고양이가 보이는가?", yesNo),
  tag(6, "venue", "장소 종류", true, "사진을 찍은 장소의 종류는 무엇인가?", [
    ["home", "집", "normal", "집 안"],
    ["restaurant", "식당", "normal", "식당이나 카페"],
    ["sea", "바다", "normal", "바다나 해변"],
    ["mountain", "산", "normal", "산이나 숲"],
    ["city", "도심", "normal", "도심의 거리나 건물"],
    ["none", "해당 없음", "none"],
  ]),
  tag(7, "selfie", "셀카", false, "셀카인가?", yesNo),
  tag(8, "event", "행사", false, "어떤 행사의 사진인가?", [
    ["birthday", "생일"],
    ["wedding", "결혼식"],
    ["graduation", "졸업식"],
    ["none", "해당 없음", "none"],
  ]),
  tag(9, "poor", "흔들리거나 어두운 사진", false, "사진이 흔들렸거나 너무 어두운가?", yesNo),
  tag(10, null, "자전거 타는 날", true, "사람이 자전거를 타고 있는가?", yesNo),
];

export const PEOPLE = new Map<PersonId, string>([
  [1, "첫째"],
  [2, "둘째"],
  [3, "지은"],
  [4, "할머니"],
]);

/** Folders of photos without a date, with their share. */
const FOLDERS: [string, number][] = [
  ["가족사진\\옛날 집", 0.09],
  ["가족사진\\제주 여름", 0.025],
  ["가족사진\\할머니 댁", 0.12],
  ["받은 사진", 0.2],
  ["휴대폰 백업\\2차 정리\\아직 이름을 정하지 않은 사진 모음", 0.24],
  ["휴대폰 백업\\카카오톡", 1],
];

const ACCOUNTS = ["sample_", "sample_photo", "travel_note"];
const PLACES = [
  ["대한민국", "제주특별자치도", "서귀포시"],
  ["대한민국", "제주특별자치도", "제주시"],
  ["대한민국", "강원특별자치도", "속초시"],
];
const pad = (n: number) => String(n).padStart(2, "0");

function makePhoto(id: PhotoId, scene: LibraryScene, random: () => number): Photo {
  // The sea appears more often, so that the searches of the mockups have results.
  const sea = random() < 0.16 ? PICTURES.filter((p) => p.looks.venue === "sea") : PICTURES;
  const picture = sea[Math.floor(random() * sea.length)] as Picture;

  let automatic: PhotoDate | null = null;
  const dated = random();
  if (dated < scene.dated) {
    const year = 2026 - Math.floor(random() ** 1.8 * 18);
    // More in the holidays.
    const month = random() < 0.5 ? ([7, 8, 12][id % 3] as number) : 1 + Math.floor(random() * 12);
    const day = 1 + Math.floor(random() * (month === 12 && year === 2026 ? 21 : 28));
    const date = `${year}-${pad(month)}-${pad(day)}`;
    const kind = dated / scene.dated;
    automatic =
      kind < scene.posted
        ? { value: `${date}T${pad(9 + (id % 12))}:20:11`, source: "post" }
        : kind < scene.posted + 0.12
          ? { value: date, source: "fileName" }
          : { value: `${date}T${pad(8 + (id % 13))}:${pad(id % 60)}:05`, source: "capture" };
  }
  let human: PhotoDate | null = null;
  if (scene.dated > 0.3 && random() < 0.05) {
    const year = 2026 - Math.floor(random() ** 1.8 * 18);
    human = { value: random() < 0.5 ? `${year}` : `${year}-07`, source: "human" };
  }

  const share = random();
  const folder = FOLDERS.find(([, limit]) => share < limit)?.[0] ?? "받은 사진";
  const account = automatic?.source === "post" ? (ACCOUNTS[id % 3] as string) : null;
  const place = scene.places && random() < 0.2 ? (PLACES[id % PLACES.length] as string[]) : [];

  const answers = new Map<number, Answer>();
  const analyzed = random() < scene.analyzed;
  for (const tag of TAGS) {
    const own = tag.builtin === null;
    if (!analyzed || (own && random() > 0.03)) continue;
    const look = picture.looks[tag.builtin ?? "bicycle"];
    const value = tag.values.find((v) => v.key === look) ?? tag.values[0];
    const luck = random();
    const state = luck < 0.14 ? "unsure" : luck < 0.24 ? "human" : "auto";
    const probability = state === "unsure" ? 0.42 + luck * 2 : 0.9 + random() * 0.099;
    answers.set(tag.id, { state, value: value?.id ?? null, probability });
  }

  const people: Photo["people"] = new Map();
  if (analyzed && picture.looks.people !== "0") {
    const names = picture.looks.people === "1" ? 1 : 2;
    for (let i = 0; i < names; i++) {
      const luck = random();
      const person = luck < 0.4 ? 1 : luck < 0.65 ? 2 : luck < 0.8 ? 3 : luck < 0.85 ? 4 : 0;
      if (person === 0) continue;
      const sure = random();
      people.set(person, sure < 0.12 ? "unsure" : sure < 0.3 ? "yes" : "auto");
    }
  }

  const file = account
    ? `${account}-${2_120_230_501_345_678_901n + BigInt(id)}-01.jpg`
    : `IMG_${String(id).padStart(5, "0")}.${id % 3 === 0 ? "HEIC" : "JPG"}`;
  const copy = id % 9 === 0 ? `D:\\백업\\여름\\${file}` : null;
  return {
    id,
    picture,
    automatic,
    human,
    folder,
    file,
    copy,
    account,
    place,
    answers,
    people,
  };
}

export const dateOf = (photo: Photo) => photo.human ?? photo.automatic;

/** Newest first, "month unknown" at the end of its year, no date last by folder and name. */
function sortKey(photo: Photo): string {
  const date = dateOf(photo)?.value;
  if (!date) return `1${photo.folder}\\${photo.file}`;
  const flip = (text: string) =>
    text.replace(/\d/g, (digit) => String(9 - Number(digit))).padEnd(19, "~");
  return `0${flip(date)}`;
}

export function makePhotos(scene: LibraryScene): Photo[] {
  const random = randomNumbers(7);
  return Array.from({ length: scene.photos }, (_, i) => makePhoto(i + 1, scene, random));
}

function dateMatch(photo: Photo, dates: DateCondition[]): "yes" | "no" | "lessPrecise" {
  if (dates.length === 0) return "yes";
  const date = dateOf(photo)?.value;
  let result: "no" | "lessPrecise" = "no";
  for (const condition of dates) {
    if (condition.type === "unknown") {
      if (!date) return "yes";
    } else if (date && condition.type === "monthUnknown") {
      if (date === String(condition.year)) return "yes";
    } else if (date && condition.type === "range") {
      const { from, to } = condition;
      const starts = date.slice(0, from.length) >= from;
      const ends = date.slice(0, to.length) <= to;
      if (starts && ends && date.length >= Math.max(from.length, to.length)) return "yes";
      if (
        date.length === 4 &&
        Math.max(from.length, to.length) > 4 &&
        date >= from.slice(0, 4) &&
        date <= to.slice(0, 4)
      ) {
        if (from.slice(0, 4) < date && date < to.slice(0, 4)) return "yes";
        result = "lessPrecise";
      }
    }
  }
  return result;
}

type Match = { sure: boolean; confirmed: boolean; notAnalyzed: boolean } | null;

function doubtsOf(photo: Photo, query: SearchQuery): Doubt[] {
  const people = query.people.filter((id) => photo.people.get(id) === "unsure");
  const tags = new Set(query.values.map((value) => value.tag));
  const unsure = TAGS.filter(
    (tag) => tags.has(tag.id) && photo.answers.get(tag.id)?.state === "unsure",
  );
  return [
    ...people.map((id) => ({ type: "person" as const, id })),
    ...unsure.map((tag) => {
      const guess = tag.values.find((value) => value.id === photo.answers.get(tag.id)?.value);
      return { type: "tag" as const, id: tag.id, saysUnknown: guess?.role === "unknown" };
    }),
  ];
}

/** 20230501, with zeros for what is unknown. */
function dayNumber(photo: Photo): number {
  const digits = dateOf(photo)?.value.slice(0, 10).replaceAll("-", "") ?? "";
  return Number(digits.padEnd(8, "0"));
}

/** People, tags, places and accounts; dates are looked at separately. */
function match(photo: Photo, query: SearchQuery): Match {
  let sure = true;
  let confirmed = query.people.length + query.values.length > 0;
  let notAnalyzed = false;
  for (const person of query.people) {
    const state = photo.people.get(person);
    if (!state) return null;
    if (state === "unsure") sure = false;
    if (state !== "yes" && state !== "faceless") confirmed = false;
  }
  for (const id of new Set(query.values.map((v) => v.tag))) {
    const answer = photo.answers.get(id);
    if (!answer) {
      notAnalyzed = true;
      continue;
    }
    if (!query.values.some((v) => v.tag === id && v.value === answer.value)) return null;
    if (answer.state === "unsure") sure = false;
    if (answer.state !== "human") confirmed = false;
  }
  if (query.places.length > 0 && !query.places.some((id) => photo.place.includes(placeName(id))))
    return null;
  if (query.accounts.length > 0 && !query.accounts.includes(photo.account ?? "")) return null;
  return { sure, confirmed, notAnalyzed };
}

const placeNames = [...new Set(PLACES.flat())];
export const placeName = (id: number) => placeNames[id - 1] ?? "";
export const places = () => placeNames.map((name, i) => ({ id: i + 1, name }));
export const accounts = () => ACCOUNTS;

function countSources(photos: Photo[]): SourceCount[] {
  const order: DateSource[] = ["human", "capture", "fileName", "post"];
  return order.map((source) => ({
    source,
    photos: photos.filter((p) => dateOf(p)?.source === source).length,
  }));
}
export { countSources };

function sectionOf(photo: Photo): Section["kind"] {
  const date = dateOf(photo)?.value;
  if (!date) return { type: "undatedFolder", folder: 1, relativePath: photo.folder };
  const year = Number(date.slice(0, 4));
  if (date.length === 4) return { type: "monthUnknown", year };
  return { type: "month", year, month: Number(date.slice(5, 7)) };
}

export function search(all: Photo[], query: SearchQuery): SearchResult {
  const sure: Photo[] = [];
  const unsure: Photo[] = [];
  const confirmed = new Set<PhotoId>();
  let notAnalyzed = 0;
  let undated = 0;
  let lessPrecise = 0;
  for (const photo of all) {
    const found = match(photo, query);
    if (!found) continue;
    const dates = dateMatch(photo, query.dates);
    if (found.notAnalyzed) {
      if (dates === "yes") notAnalyzed++;
      continue;
    }
    if (dates !== "yes") {
      if (dates === "lessPrecise") lessPrecise++;
      else if (!dateOf(photo) && found.sure) undated++;
      continue;
    }
    if (found.confirmed) confirmed.add(photo.id);
    (found.sure ? sure : unsure).push(photo);
  }
  const shown =
    query.unsure === "hide" ? sure : query.unsure === "only" ? unsure : [...sure, ...unsure];
  const fromSource = (photo: Photo) =>
    query.dateSources.length === 0 ||
    query.dateSources.some((source) => source === dateOf(photo)?.source);
  const listed = shown
    .filter(fromSource)
    .map((photo) => ({ photo, key: sortKey(photo) }))
    .sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : a.photo.id - b.photo.id))
    .map(({ photo }) => photo);

  const sections: Section[] = [];
  let last = "";
  for (const photo of listed) {
    const kind = sectionOf(photo);
    const key = JSON.stringify(kind);
    if (key !== last) sections.push({ kind, count: 0 });
    (sections.at(-1) as Section).count++;
    last = key;
  }
  const listedUnsure = query.unsure === "hide" ? [] : unsure.filter(fromSource);
  const marked = query.people.length + query.values.length > 0;
  return {
    photos: listed.map((p) => p.id),
    ratios: listed.map((p) => p.picture.width / p.picture.height),
    sections,
    days: listed.map(dayNumber),
    unsure: listedUnsure.map((p) => p.id),
    doubts: listedUnsure.map((p) => doubtsOf(p, query)),
    confirmed: marked ? listed.filter((p) => confirmed.has(p.id)).map((p) => p.id) : [],
    posted: listed.filter((p) => dateOf(p)?.source === "post").map((p) => p.id),
    sureCount: sure.filter(fromSource).length,
    unsureCount: unsure.filter(fromSource).length,
    dateSources: countSources(shown),
    notAnalyzed,
    undated,
    lessPrecise,
  };
}

/** Tags whose question was changed, with the photos that were asked the new one. */
export const askedAgain = new Map<number, Set<PhotoId>>();

/** Counts of all tags, from the answers of all photos. */
export function countTags(all: Photo[]) {
  for (const tag of TAGS) {
    const counts = noCounts();
    const fresh = askedAgain.get(tag.id);
    for (const photo of all) {
      const answer = photo.answers.get(tag.id);
      if (fresh && answer && answer.state !== "human" && !fresh.has(photo.id)) counts.outdated++;
      const role = tag.values.find((v) => v.id === answer?.value)?.role;
      if (!answer) counts.notAnalyzed++;
      else if (answer.state === "notApplicable") counts.notApplicable++;
      else if (answer.state === "human") counts.confirmed++;
      else if (answer.state === "unsure") {
        counts.unsure++;
        if (role !== "none" && role !== "unknown") counts.toReview++;
      } else counts.auto++;
    }
    tag.counts = counts;
  }
}

/** A square around a face, half as large again, inside the photo. */
export function faceCrop({ picture }: Photo, index: number): string {
  const { width: w, height: h } = picture;
  const face = picture.faces[index] ?? { left: 0.3, top: 0.2, width: 0.4, height: 0.4 };
  const size = Math.min(w, h, Math.max(face.width * w, face.height * h) * 1.5);
  const inside = (center: number, limit: number) =>
    Math.max(0, Math.min(limit - size, center - size / 2));
  const x = inside((face.left + face.width / 2) * w, w);
  const y = inside((face.top + face.height / 2) * h, h);
  return [x, y, size, w, h].map(Math.round).join(",");
}
