import { expect, test, vi } from "vitest";
import { navigation } from "./navigation.svelte";

test("each part with unfinished work is asked, and only its own question ends with it", () => {
  navigation.open("tags");
  const [first, second] = [vi.fn(), vi.fn()];
  const stop = navigation.askBeforeLeaving(first);
  navigation.askBeforeLeaving(second);

  navigation.open("photos");
  expect(first).toHaveBeenCalledOnce();
  expect(second).not.toHaveBeenCalled();
  stop();

  navigation.open("photos");
  expect(first).toHaveBeenCalledOnce();
  expect(navigation.screen).toBe("tags");
  (second.mock.calls[0]?.[0] as () => void)();
  expect(navigation.screen).toBe("photos");

  navigation.open("tags");
  expect(second).toHaveBeenCalledOnce();
  expect(navigation.screen).toBe("tags");
});
