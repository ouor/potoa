import { fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import PhotoTile from "./PhotoTile.svelte";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

test("a picture that did not come is asked for again a little later", async () => {
  const { container, rerender } = render(PhotoTile, { photo: 3 });
  const image = () => container.querySelector("img");
  const first = image()!.src;
  async function fail() {
    await fireEvent.error(image()!);
    vi.runAllTimers();
    await tick();
  }

  await fireEvent.error(image()!);
  expect(image()!.src).toBe(first);
  vi.runAllTimers();
  await tick();
  expect(image()!.src).toBe(`${first}?again=1`);
  await fail();
  expect(image()!.src).toBe(`${first}?again=2`);
  await fail();
  expect(image()).toBeNull();

  await rerender({ photo: 4 });
  expect(image()!.src).not.toContain("again");
});
