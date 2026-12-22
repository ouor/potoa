import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands, unwrap } from "$lib/api";
import { emptyQuery } from "$lib/app/query";
import { hold } from "$lib/testing/hold";
import { giveSize } from "$lib/testing/size";
import InApp from "$lib/testing/InApp.svelte";
import type { Component } from "svelte";
import Screen from "./Screen.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("what is known about the photo before gets no answers after moving on", async () => {
  giveSize();
  const { photos } = await unwrap(commands.searchPhotos(emptyQuery));
  let at = 0;
  for (; at < photos.length - 1; at++) {
    const detail = await unwrap(commands.getPhoto(photos[at] ?? 0));
    if (detail.unsurePeople.length > 0) break;
  }
  const [first, second] = photos.slice(at);
  if (first === undefined || second === undefined) throw new Error("no unsure person");
  const setPerson = vi.spyOn(commands, "setPerson");
  const { rerender } = render(InApp, {
    of: Screen as Component,
    photos: [first, second],
    index: 0,
    onmove: () => {},
  });
  const [right] = await screen.findAllByRole("button", { name: /맞아요$/ });
  const details = hold("getPhoto");
  await rerender({ index: 1 });
  await details.waits();
  if (right) await fireEvent.click(right);
  expect(setPerson).not.toHaveBeenCalled();
  details.letGo(true);

  // Back on the first photo the answer is recorded there.
  await rerender({ index: 0 });
  const [again] = await screen.findAllByRole("button", { name: /맞아요$/ });
  await vi.waitFor(async () => {
    if (again) await fireEvent.click(again);
    expect(setPerson).toHaveBeenCalled();
  });
  expect(setPerson.mock.calls[0]?.[0]).toEqual([first]);
}, 20_000);
