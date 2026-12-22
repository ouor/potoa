import { fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import PhotoTile from "./PhotoTile.svelte";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

test("a picture that did not come is asked for again a little later", async () => {
  const { container, rerender } = render(PhotoTile, { photo: 3 });
  const image = () => container.querySelector("img");
  const src = () => image()?.src;
  const first = src();
  async function fail() {
    await fireEvent.error(image() as Element);
    vi.runAllTimers();
    await tick();
  }

  await fireEvent.error(image() as Element);
  expect(src()).toBe(first);
  vi.runAllTimers();
  await tick();
  expect(src()).toBe(`${first}?again=1`);
  await fail();
  expect(src()).toBe(`${first}?again=2`);
  await fail();
  expect(image()).toBeNull();

  await rerender({ photo: 4 });
  expect(src()).not.toContain("again");
});
