import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { undo } from "$lib/app/changes";
import { library } from "$lib/app/library.svelte";
import { navigation } from "$lib/app/navigation.svelte";
import { say } from "$lib/app/toasts.svelte";
import Screen from "./Screen.svelte";
import { tagsView } from "./view.svelte";

vi.mock("$lib/app/toasts.svelte", { spy: true });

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

test("a tag that is switched on tells how many tags there are to check", async () => {
  library.changed(true);
  navigation.open("tags");
  tagsView.openList();
  render(Screen);
  const off = await waitFor(() => {
    const tag = library.tags.find((each) => !each.enabled && !each.draft);
    if (!tag) throw new Error("no tag");
    return tag;
  });
  library.tags = library.tags.map((tag) =>
    tag.id === off.id ? { ...tag, counts: { ...tag.counts, toReview: 12 } } : tag,
  );
  await tick();
  await fireEvent.click(screen.getByRole("switch", { name: new RegExp(off.name) }));
  await waitFor(() =>
    expect(say).toHaveBeenCalledWith(
      expect.stringMatching(/켰어요\. 확인할 태그 12개가 검토함에 들어갔어요$/),
      expect.anything(),
    ),
  );
});
