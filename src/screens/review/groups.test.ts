import { expect, test } from "vitest";
import { commands, unwrap, type ReviewGroup } from "$lib/api";
import { byTag } from "./groups";

test("a tag first asks for what is there, also when fewer photos wait for it", async () => {
  const tags = await unwrap(commands.listTags());
  const food = tags.find((tag) => tag.builtin === "food");
  const venue = tags.find((tag) => tag.builtin === "venue");
  if (!food || !venue) throw new Error("missing built-in tags");
  const [yes, no] = food.values;
  const [home, restaurant] = venue.values;
  const group = (tag: number, value = 0, photos = 0): ReviewGroup => ({
    list: "unsure",
    tag,
    value,
    photos,
    preview: [],
  });
  const sorted = byTag(
    [
      group(venue.id, home?.id, 10),
      group(food.id, no?.id, 1440),
      group(venue.id, restaurant?.id, 20),
      group(food.id, yes?.id, 60),
    ],
    (id) => tags.find((tag) => tag.id === id),
  );
  expect(sorted.flatMap(({ groups }) => groups.map(({ value }) => value))).toEqual([
    yes?.id,
    no?.id,
    restaurant?.id,
    home?.id,
  ]);
});
