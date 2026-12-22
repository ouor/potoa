import { fireEvent, render, screen } from "@testing-library/svelte";
import { expect, test } from "vitest";
import App from "./App.svelte";

test("the menu opens its screen and marks it", async () => {
  render(App);
  const review = screen.getByRole("button", { name: "검토" });
  expect(review.getAttribute("aria-current")).toBeNull();
  await fireEvent.click(review);
  expect(review.getAttribute("aria-current")).toBe("page");
  expect(screen.getByRole("heading", { name: "검토함" })).toBeTruthy();
});
