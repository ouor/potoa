import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { commands, unwrap, type ReviewGroup } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { hold } from "$lib/testing/hold";
import { giveSize } from "$lib/testing/size";
import Session from "./Session.svelte";

const tiles = () => [...document.querySelectorAll<HTMLElement>("[data-photo]")];
const ids = () => tiles().map((tile) => tile.dataset.photo);
const wrong = () => tiles().filter((tile) => tile.getAttribute("aria-pressed") === "true");
/** Longer than the moment in which a new page takes no Enter. */
const settle = () => new Promise((done) => setTimeout(done, 350));
const enter = () => fireEvent.keyDown(document.body, { key: "Enter", code: "Enter" });
const takeBack = () => fireEvent.keyDown(document.body, { key: "z", code: "KeyZ", ctrlKey: true });

let groups: ReviewGroup[];
/** Asks about one group of unsure photos: the largest, or the smallest. */
async function start(size: "large" | "small") {
  const sorted = groups.toSorted((a, b) => a.photos - b.photos);
  const group = size === "small" ? sorted[0] : sorted.at(-1);
  if (!group) throw new Error("no group");
  render(Session, { groups: [group], onleave: () => {}, onnext: () => {} });
  await vi.waitFor(() => expect(tiles().length).toBeGreaterThan(0));
  await settle();
  return group;
}

beforeEach(async () => {
  giveSize();
  library.changed(true);
  await vi.waitFor(() => expect(library.tags.length).toBeGreaterThan(0));
  const all = await unwrap(commands.listReviewGroups());
  const yesNo = (id: number) => library.tag(id)?.kind === "yesNo";
  groups = all.filter((group) => group.list === "unsure" && yesNo(group.tag));
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("a page taken back is not covered by the next one", async () => {
  await start("large");
  const first = ids();
  const [marked] = tiles();
  if (marked) await fireEvent.click(marked);
  const pages = hold("getReviewPage");
  await enter();
  await pages.waits();
  await takeBack();
  await settle();
  pages.letGo(true);
  await settle();
  expect(ids()).toEqual(first);
  expect(wrong().map((tile) => tile.dataset.photo)).toEqual([first[0]]);
});

test("Ctrl+Z while the answer is being recorded takes it back afterwards", async () => {
  await start("large");
  const first = ids();
  const answers = hold("submitReview");
  await enter();
  await answers.waits();
  await takeBack();
  answers.letGo(true);
  const undoReview = vi.spyOn(commands, "undoReview");
  await vi.waitFor(() => expect(undoReview).toHaveBeenCalledTimes(1));
  await settle();
  expect(ids()).toEqual(first);
});

test("the last page is confirmed once", async () => {
  const group = await start("small");
  expect(tiles()).toHaveLength(group.photos);
  const submitReview = vi.spyOn(commands, "submitReview");
  const rest = hold("listReviewGroups");
  await enter();
  await rest.waits();
  await settle();
  await enter();
  await settle();
  expect(submitReview).toHaveBeenCalledTimes(1);
  rest.letGo(true);
  await screen.findByText(new RegExp(`^${group.photos}장 중 ${group.photos}장`));
});

test("a photo pressed while the page is being recorded is not marked for nothing", async () => {
  await start("large");
  const answers = hold("submitReview");
  await enter();
  await answers.waits();
  const [photo] = tiles();
  if (photo) await fireEvent.click(photo);
  expect(wrong()).toHaveLength(0);
  answers.letGo(true);
});
