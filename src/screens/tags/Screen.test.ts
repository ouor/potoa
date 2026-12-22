import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test } from "vitest";
import { commands } from "$lib/api";
import { undo } from "$lib/app/changes";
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

test("taking back a switched tag leaves nothing for Ctrl+Z to switch again", async () => {
  library.changed(true);
  navigation.openMenu("tags");
  render(Screen);
  const toggle = await screen.findByRole("switch", { name: /음식/ });
  const before = toggle.getAttribute("aria-checked");
  await fireEvent.click(toggle);
  await waitFor(() => expect(toggle.getAttribute("aria-checked")).not.toBe(before));
  await undo();
  await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe(before));
  const last = await commands.getLastChange();
  expect(last.status === "ok" && last.data).toBeNull();
});
