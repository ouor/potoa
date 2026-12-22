import { commands, type Suggestion } from "$lib/api";
import { emptyQuery } from "$lib/app/query";
import { search } from "$lib/app/search.svelte";
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import SearchBar from "./SearchBar.svelte";

const person: Suggestion = { target: { type: "person", id: 1 }, label: "바다빛", photos: 900 };
const sea: Suggestion = {
  target: { type: "value", value: { tag: 5, value: 53 } },
  label: "바다",
  photos: 12,
};
const year: Suggestion = {
  target: { type: "date", from: "2023", to: "2023" },
  label: "2023",
  photos: 3,
};

let bar: ReturnType<typeof mount>;
const input = () => document.querySelector("[data-search]") as HTMLInputElement;
const highlighted = () => {
  return [...document.querySelectorAll(".list:not(.quiet) [data-command-item][data-selected]")];
};
const press = (key: string) =>
  input().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
function type(text: string) {
  input().value = text;
  input().dispatchEvent(new InputEvent("input", { bubbles: true }));
  flushSync();
}
/** Waits for what bits-ui does after a frame, however busy the machine is. */
const showsFirst = (text: string) =>
  vi.waitFor(() => {
    expect(highlighted()).toHaveLength(1);
    expect(highlighted()[0]?.textContent).toContain(text);
  });

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  Element.prototype.scrollIntoView = () => {};
  search.query = emptyQuery;
  bar = mount(SearchBar, { target: document.body });
  input().focus();
});
afterEach(async () => {
  await unmount(bar);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test("Enter adds the best match, which is highlighted whatever its kind", async () => {
  const items = [sea, person, year];
  vi.spyOn(commands, "suggest").mockResolvedValue({
    status: "ok",
    data: { items, noPlaces: false },
  });
  type("바다");
  await showsFirst("12장");
  press("Enter");
  expect(search.query).toMatchObject({ values: [{ tag: 5, value: 53 }], people: [], dates: [] });
  // The list would hide the photos just found.
  flushSync();
  expect(document.querySelector(".list")).toBeNull();
  press("ArrowDown");
  await showsFirst("12장");
});

test("what would find nothing comes last, and only when it was typed", async () => {
  const indoors: Suggestion = {
    target: { type: "value", value: { tag: 2, value: 21 } },
    label: "실내",
    photos: 0,
  };
  const suggest = vi.spyOn(commands, "suggest");
  suggest.mockResolvedValue({ status: "ok", data: { items: [indoors, person], noPlaces: false } });
  type("실");
  await showsFirst("바다빛");
  const rows = [...document.querySelectorAll(".list [data-command-item]")];
  expect(rows.at(-1)?.closest(".useless")).not.toBeNull();
  type("");
  await vi.waitFor(() => expect(document.querySelector(".list")?.textContent).toContain("바다빛"));
  expect(document.querySelectorAll(".list [data-command-item]")).toHaveLength(1);

  suggest.mockResolvedValue({ status: "ok", data: { items: [indoors], noPlaces: false } });
  type("실내");
  await vi.waitFor(() =>
    expect(document.querySelectorAll(".list [data-command-item]")).toHaveLength(1),
  );
  press("Enter");
  expect(search.query).toEqual(emptyQuery);
});

test("the arrows move what Enter adds", async () => {
  vi.spyOn(commands, "suggest").mockResolvedValue({
    status: "ok",
    data: { items: [sea, person], noPlaces: false },
  });
  type("바다");
  await showsFirst("12장");
  press("ArrowDown");
  await showsFirst("바다빛");
  press("Enter");
  expect(search.query).toMatchObject({ values: [], people: [1] });
});

test("an early Enter waits for the new text and nothing old is highlighted", async () => {
  const suggest = vi.spyOn(commands, "suggest");
  suggest.mockResolvedValue({ status: "ok", data: { items: [person], noPlaces: false } });
  type("바");
  await showsFirst("바다빛");
  suggest.mockResolvedValue({ status: "ok", data: { items: [sea, person], noPlaces: false } });
  type("바다");
  expect(highlighted()).toHaveLength(0);
  press("Enter");
  expect(search.query).toEqual(emptyQuery);
  await vi.waitFor(() => {
    expect(search.query).toMatchObject({ values: [{ tag: 5, value: 53 }], people: [] });
  });
});
