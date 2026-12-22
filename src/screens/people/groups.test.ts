import { expect, test } from "vitest";
import { settle } from "./groups";

const card = (id: number, photos: number, cover = id * 10) => ({ id, photos, cover });

test("cards with a name being typed stay, the others keep their order, new ones come last", () => {
  const shown = { unnamed: [card(1, 9), card(2, 7), card(3, 5)], hidden: [card(4, 1)] };
  const now = { unnamed: [card(6, 20), card(3, 12), card(4, 8), card(1, 9)], hidden: [card(7, 1)] };
  expect(settle(shown, now, new Set())).toEqual(now);
  const settled = settle(shown, now, new Set([2, 4]));
  // 2 is gone and 4 has grown, but both are being named.
  expect(settled.unnamed).toEqual([card(1, 9), card(2, 7), card(3, 12), card(6, 20)]);
  expect(settled.hidden).toEqual([card(4, 1), card(7, 1)]);
});
