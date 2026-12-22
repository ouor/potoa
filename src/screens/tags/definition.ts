/** Writing and checking tags. The rules are those of `crates/core/src/criteria.rs`. */
import type { AppError, Tag, TagDefinition } from "$lib/api";

export const NONE = "해당 없음";
export const MAX_VALUES = 8;
const MAX_NAME = 20;
const MAX_BYTES = 64;
const MAX_TEXT = 200;
/** The question and all criteria together. */
const MAX_TOGETHER = 1200;

/**
 * What is wrong, by field: `name`, `question`, `values`, `values.0`, `values.0.criterion`,
 * and `together` for the question and the criteria as a whole.
 */
export type Problems = Partial<Record<string, string>>;

/** Words by the reason the app gives. */
const WORDS: Record<string, string> = {
  empty: "비워 둘 수 없어요",
  taken: "이미 있는 이름이에요",
  tooLong: "20자까지 쓸 수 있어요",
  tooLongTogether: "묻는 말과 기준이 너무 길어요. 조금씩 줄여 주세요",
  tooManyBytes: "이름이 너무 길어요. 조금 줄여 주세요",
  forbiddenCharacter: "쉼표와 세미콜론은 쓸 수 없어요",
  valueCount: "값은 2개에서 8개까지 만들 수 있어요",
  inUse: "직접 확인한 사진이 있는 값은 지울 수 없어요",
  fixed: "이 태그에서는 바꿀 수 없어요",
};

export function definitionOf(tag: Tag): TagDefinition {
  return {
    name: tag.name,
    kind: tag.kind,
    scope: tag.scope,
    question: tag.question,
    values: tag.values.map(({ label, criterion }) => ({ label, criterion })),
  };
}

export const emptyDefinition = (name = ""): TagDefinition => ({
  name,
  kind: "yesNo",
  scope: "ordinaryPhotos",
  question: "",
  values: [],
});

/** "해당 없음", "없음" and "모르겠음" are there for photos that fit nothing else. */
export const isWayOut = (label: string) => [NONE, "없음", "모르겠음"].includes(label.trim());

/** Yes/no questions have no criteria or both, so the form always has two to fill in. */
export function criteriaOf(definition: TagDefinition) {
  if (definition.kind === "choice") return definition.values;
  return ["예", "아니오"].map((label, i) => ({
    label,
    criterion: definition.values[i]?.criterion ?? "",
  }));
}

/** What the model reads. A new name or scope alone needs no new trial. */
export function sameQuestion(a: TagDefinition, b: TagDefinition): boolean {
  const essence = (definition: TagDefinition) => {
    const criteria = criteriaOf(definition).map((v) => [v.label.trim(), v.criterion.trim()]);
    return JSON.stringify([definition.question.trim(), definition.kind, criteria]);
  };
  return essence(a) === essence(b);
}

function nameProblem(name: string, taken: Set<string>): string | null {
  const text = name.trim();
  if (text === "") return "이름을 적어 주세요";
  if (/[,;]/.test(text)) return WORDS.forbiddenCharacter ?? null;
  if ([...text].length > MAX_NAME) return WORDS.tooLong ?? null;
  if (new TextEncoder().encode(text).length > MAX_BYTES) return WORDS.tooManyBytes ?? null;
  return taken.has(text.toLowerCase()) ? (WORDS.taken ?? null) : null;
}

/** Everything that keeps `definition` from being tried. `self`: the tag it belongs to. */
export function problemsOf(definition: TagDefinition, tags: Tag[], self?: Tag): Problems {
  const problems: Problems = {};
  const put = (field: string, problem: string | null | undefined) => {
    if (problem && !problems[field]) problems[field] = problem;
  };
  const taken = new Set(
    tags
      .filter((tag) => tag.id !== self?.id)
      .flatMap((tag) => [
        tag.name,
        ...tag.values.filter((value) => value.role === "normal").map((value) => value.label),
      ])
      .map((word) => word.toLowerCase()),
  );
  // The words of a built-in tag are fixed.
  const named = !self?.builtin;
  if (named) put("name", nameProblem(definition.name, taken));
  taken.add(definition.name.trim().toLowerCase());

  const { question } = definition;
  if (question.trim() === "") put("question", "AI가 사진을 볼 때 물어볼 말을 적어 주세요");
  if ([...question.trim()].length > MAX_TEXT) put("question", "200자까지 쓸 수 있어요");

  const criteria = criteriaOf(definition);
  const isChoice = definition.kind === "choice";
  criteria.forEach(({ criterion }, i) => {
    if ([...criterion.trim()].length > MAX_TEXT)
      put(`values.${i}.criterion`, "200자까지 쓸 수 있어요");
  });
  // As the app stores them: a value without a criterion is asked by its name.
  const texts = [question, ...criteria.map((v) => v.criterion.trim() || (isChoice ? v.label : ""))];
  if (isChoice && !criteria.some(({ label }) => isWayOut(label))) texts.push(NONE);
  const over = texts.reduce((sum, text) => sum + [...text.trim()].length, -MAX_TOGETHER);
  if (over > 0) put("together", `묻는 말과 기준이 너무 길어요. 모두 합쳐 ${over}자를 줄여 주세요`);
  if (definition.kind === "yesNo") {
    const filled = criteria.filter(({ criterion }) => criterion.trim() !== "").length;
    criteria.forEach(({ criterion }, i) => {
      if (filled === 1 && criterion.trim() === "")
        put(`values.${i}.criterion`, "둘 다 적거나 둘 다 비워 주세요");
    });
  } else if (named) {
    criteria.forEach(({ label }, i) => {
      if (isWayOut(label)) return;
      put(`values.${i}`, nameProblem(label, taken));
      taken.add(label.trim().toLowerCase());
    });
    const own = criteria.filter(({ label }) => !isWayOut(label)).length;
    if (own < 2) put("values", "값을 2개 이상 적어 주세요");
    if (own > MAX_VALUES) put("values", "값은 8개까지 만들 수 있어요");
  }
  return problems;
}

/** The same for an answer of the app, or `null` when it is about something else. */
export function problemsIn(error: AppError): Problems | null {
  if (error.code !== "invalidInput" || !error.field) return null;
  const field = error.detail === "tooLongTogether" ? "together" : error.field;
  return { [field]: WORDS[error.detail] ?? "이 내용은 쓸 수 없어요" };
}
