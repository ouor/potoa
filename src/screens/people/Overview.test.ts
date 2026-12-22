import { cleanup, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import Overview from "./Overview.svelte";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("the groups are read once, and once more after a change", async () => {
  const getPeople = vi.spyOn(commands, "getPeople");
  render(Overview, { from: null, onopen: () => {} });
  await screen.findByRole("heading", { name: "누구인가요?" });
  const rest = () => new Promise((done) => setTimeout(done, 300));
  await rest();
  expect(getPeople).toHaveBeenCalledTimes(1);
  // One is for the numbers in the menu.
  library.changed(false);
  await rest();
  expect(getPeople).toHaveBeenCalledTimes(3);
});
