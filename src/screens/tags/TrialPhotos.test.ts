/** Answers faster than the app: each click counts from what the one before it did. */
import { fireEvent, render, waitFor } from "@testing-library/svelte";
import { beforeAll, expect, test, vi } from "vitest";
import { commands, unwrap, type Tag } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import TrialPhotos from "./TrialPhotos.svelte";

beforeAll(() => {
  // jsdom measures nothing.
  Element.prototype.scrollIntoView = () => undefined;
  const nothing = () => undefined;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe = nothing;
      unobserve = nothing;
      disconnect = nothing;
    },
  );
});

const later = () => new Promise((done) => setTimeout(done, 60));

test("a second quick click on a photo takes the first one back", async () => {
  library.changed(true);
  const tags = await unwrap(commands.listTags());
  const tag = tags.find(({ name }) => name === "음식") as Tag;
  const yes = tag.values.find(({ role }) => role === "yes");
  const no = tag.values.find(({ role }) => role === "no");
  const { photos } = await unwrap(commands.getTrialResult(tag.id));
  const sure = photos.find(({ state, value }) => state === "auto" && value === yes?.id);
  if (!sure || !no) throw new Error("no photo to correct");

  const { setTagValue, getTrialResult } = commands;
  const given = vi.spyOn(commands, "setTagValue").mockImplementation(async (...args) => {
    await later();
    return setTagValue(...args);
  });
  vi.spyOn(commands, "getTrialResult").mockImplementation(async (...args) => {
    await later();
    return getTrialResult(...args);
  });

  const result = { toReview: 0, expectedReviews: 0, notWorthReviewing: 0, warn: false, share: 0 };
  render(TrialPhotos, { tag, result, extra: null });
  const tile = await waitFor(() => {
    const found = document.querySelector<HTMLElement>(`[data-photo="${sure.photo}"]`);
    if (!found) throw new Error("not shown yet");
    return found;
  });
  await fireEvent.click(tile);
  await fireEvent.click(tile);

  await waitFor(() => expect(given).toHaveBeenCalledTimes(2));
  expect(given.mock.calls.map(([, , value]) => value)).toEqual([no.id, null]);
});
