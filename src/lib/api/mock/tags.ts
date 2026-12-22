/** The tags screen: list, making, trial and applying. */
import { ok, type Answers } from "./core";
import { TAGS } from "./library";

export const tagAnswers: Answers = {
  listTags: () => ok(TAGS.map((tag) => ({ ...tag }))),
};
