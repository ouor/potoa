import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, expect, test, vi, type MockInstance } from "vitest";
import { commands } from "$lib/api";
import { copies } from "$lib/app/copies.svelte";
import { library } from "$lib/app/library.svelte";
import { emptyQuery } from "$lib/app/query";
import { search } from "$lib/app/search.svelte";
import { giveSize } from "$lib/testing/size";
import { hold } from "$lib/testing/hold";
import Screen from "./Screen.svelte";

const tiles = () =>
  [...document.querySelectorAll<HTMLElement>("[data-photo]")].map((tile) =>
    Number(tile.dataset.photo),
  );
const focused = () => Number((document.activeElement as HTMLElement | null)?.dataset.photo);
const press = async (code: string, init: KeyboardEventInit = {}) => {
  await fireEvent.keyDown(document.activeElement ?? document.body, { code, key: code, ...init });
  for (let i = 0; i < 5; i++) await tick();
};
/** Until changes of a moment ago have been read. */
const settle = () => new Promise((done) => setTimeout(done, 200));

let setTagValue: MockInstance<typeof commands.setTagValue>;
const answers = () => setTagValue.mock.calls.map(([photos, , value]) => [photos, value]);

/** The unsure photos of a tag with yes and no, with the focus on the first one. */
beforeEach(async () => {
  giveSize();
  library.changed(true);
  await vi.waitFor(() => expect(library.tags.length).toBeGreaterThan(0));
  await settle();
  const tag = library.tags.find((tag) => tag.kind === "yesNo" && tag.counts.unsure > 3);
  if (!tag) throw new Error("no tag");
  const [yes] = tag.values;
  if (!yes) throw new Error("no value");
  await search.open({ ...emptyQuery, values: [{ tag: tag.id, value: yes.id }], unsure: "only" });
  setTagValue = vi.spyOn(commands, "setTagValue");
  render(Screen);
  await vi.waitFor(() => expect(tiles().length).toBeGreaterThan(3));
  await settle();
  document.querySelector<HTMLElement>("[data-photo]")?.focus();
  await vi.waitFor(() => expect(document.querySelector("[data-answer=yes]")).toBeTruthy());
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("a key right after an answer is for the next photo", async () => {
  const [first, second] = tiles();
  const results = hold("searchPhotos");
  await press("KeyY");
  await press("KeyN");
  expect(answers().map(([photos]) => photos)).toEqual([[first], [second]]);
  expect(answers()[0]?.[1]).not.toBe(answers()[1]?.[1]);
  results.letGo(true);
});

test("an answered photo takes no second answer, and one held key gives one answer", async () => {
  const [first] = tiles();
  const results = hold("searchPhotos");
  await press("KeyY");
  document.querySelector<HTMLElement>(`[data-photo="${first}"]`)?.focus();
  await press("KeyN");
  expect(answers()).toHaveLength(1);
  document.querySelector<HTMLElement>(`[data-photo]:not([data-photo="${first}"])`)?.focus();
  await press("KeyY", { repeat: true });
  expect(answers()).toHaveLength(1);
  results.letGo(true);
});

test("an answer that was not recorded can be given again", async () => {
  const [first] = tiles();
  const error = { code: "internal", detail: "", field: null, shortage: null } as const;
  setTagValue.mockResolvedValueOnce({ status: "error", error });
  await press("KeyY");
  document.querySelector<HTMLElement>(`[data-photo="${first}"]`)?.focus();
  await vi.waitFor(async () => {
    await press("KeyY");
    expect(answers()).toHaveLength(2);
  });
  expect(answers()[1]?.[0]).toEqual([first]);
});

test("the answered photo leaves although an analysis finds something meanwhile", async () => {
  const [first, second] = tiles();
  const results = hold("searchPhotos");
  await press("KeyY");
  await results.waits();
  library.changed(false);
  await results.waits(2);
  results.letGo(true);
  await vi.waitFor(() => expect(tiles()).not.toContain(first));
  expect(search.waiting).toBeNull();
  await vi.waitFor(() => expect(focused()).toBe(second));
});

test("a search asks once", async () => {
  const searchPhotos = vi.spyOn(commands, "searchPhotos");
  await search.open({ ...search.query, unsure: "include" });
  await settle();
  expect(searchPhotos).toHaveBeenCalledTimes(1);
});

test("the button copies the photos on screen, not those found since", async () => {
  await search.open({ ...search.query, unsure: "include" });
  const shown = search.result?.photos ?? [];
  const [last] = shown.slice(-1);
  const newer = { ...search.result, photos: [...shown, 999_999] } as typeof search.result;
  search.waiting = newer;
  await settle();
  await fireEvent.click(await screen.findByRole("button", { name: /폴더로 복사$/ }));
  expect(copies.target).toEqual({ query: search.shown, photos: shown });
  expect(last).toBeDefined();
  copies.shown = null;
});

test("photos analysed since are not called left out", async () => {
  const { result } = search;
  if (!result) throw new Error("no result");
  const left = /아직 분석 안 된 사진/;
  search.result = { ...result, notAnalyzed: 414 };
  await settle();
  expect(screen.getByText(left)).toBeTruthy();
  search.waiting = { ...result, photos: [...result.photos, 999_999], notAnalyzed: 0 };
  await tick();
  expect(screen.queryByText(left)).toBeNull();
});
