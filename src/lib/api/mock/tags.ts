/** The tags screen: list, making, trial and applying. */
import { emit, fail, ok, type Answers } from "./core";
import { TAGS } from "./library";

export const tagAnswers: Answers = {
  listTags: () => ok(TAGS.map((tag) => ({ ...tag }))),
  setStrictness: (id, strictness) => {
    const tag = TAGS.find((candidate) => candidate.id === id);
    if (!tag) return fail("notFound");
    tag.strictness = strictness;
    emit({ type: "libraryChanged" });
    return ok(null);
  },
};
