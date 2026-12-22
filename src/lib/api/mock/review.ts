/** The review screen. */
import { ok, photos, type Answers } from "./core";
import { TAGS } from "./library";

export const reviewAnswers: Answers = {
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
};
