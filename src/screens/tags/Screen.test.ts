import { cleanup, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test } from "vitest";
import { library } from "$lib/app/library.svelte";
import { navigation } from "$lib/app/navigation.svelte";
import Screen from "./Screen.svelte";
import { tagsView } from "./view.svelte";

afterEach(cleanup);

test("the menu leads to the list, and other screens to the result of the trial", async () => {
  library.changed(true);
  tagsView.openTrial(null);
  navigation.open("tags");
  const { unmount } = render(Screen);
  await tick();
  expect(tagsView.current).toBe("trial");
  unmount();

  navigation.open("photos");
  navigation.openMenu("tags");
  render(Screen);
  await tick();
  expect(screen.getByRole("list", { name: "태그 목록" })).toBeTruthy();

  // Also when the screen is open already.
  tagsView.openTrial(null);
  await tick();
  navigation.openMenu("tags");
  await tick();
  expect(tagsView.current).toBe("list");
});

test("the menu asks before a changed question is lost", async () => {
  navigation.open("tags");
  tagsView.openTrial(null);
  render(Screen);
  await tick();
  tagsView.unsaved = true;
  navigation.openMenu("tags");
  await tick();
  expect(tagsView.current).toBe("trial");
  tagsView.giveUp();
  expect(tagsView.current).toBe("list");
});
