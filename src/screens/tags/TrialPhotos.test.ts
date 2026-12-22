/** Clicks faster than the app: each counts from what the one before it did. */
import { fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeAll, expect, test, vi } from "vitest";
import { commands, unwrap, type Tag } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { giveSize } from "$lib/testing/size";
import { hold } from "$lib/testing/hold";
import TrialPhotos from "./TrialPhotos.svelte";

beforeAll(() => giveSize());
afterEach(() => vi.restoreAllMocks());

test("a second quick click on a photo takes the first one back", async () => {
  library.changed(true);
  const tags = await unwrap(commands.listTags());
  const tag = tags.find(({ name }) => name === "음식") as Tag;
  const yes = tag.values.find(({ role }) => role === "yes");
  const no = tag.values.find(({ role }) => role === "no");
  const { photos } = await unwrap(commands.getTrialResult(tag.id));
  const sure = photos.find(({ state, value }) => state === "auto" && value === yes?.id);
  if (!sure || !no) throw new Error("no photo to correct");

  const [given, read] = [hold("setTagValue"), hold("getTrialResult")];
  const result = { toReview: 0, expectedReviews: 0, notWorthReviewing: 0, warn: false, share: 0 };
  render(TrialPhotos, { tag, result, extra: null });
  await read.waits();
  read.letGo(true);
  const tile = await waitFor(() => {
    const found = document.querySelector<HTMLElement>(`[data-photo="${sure.photo}"]`);
    if (!found) throw new Error("not shown yet");
    return found;
  });
  await fireEvent.click(tile);
  await fireEvent.click(tile);

  await given.waits();
  given.letGo(true);
  await waitFor(() => expect(given.calls).toHaveLength(2));
  expect(given.calls.map(([, , value]) => value)).toEqual([no.id, null]);
});
