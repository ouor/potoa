import { fireEvent, render } from "@testing-library/svelte";
import { expect, test } from "vitest";
import PhotoTile from "./PhotoTile.svelte";

test("a picture that did not come is asked for once more", async () => {
  const { container } = render(PhotoTile, { photo: 3 });
  const image = () => container.querySelector("img");
  const first = image()!.src;
  await fireEvent.error(image()!);
  expect(image()!.src).toBe(`${first}?again`);
  await fireEvent.error(image()!);
  expect(image()).toBeNull();
});
