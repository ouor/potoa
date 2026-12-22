import { expect, test } from "vitest";
import { GAP, itemAt, layOut, neighbour, rowOf, type Row } from "./grid-layout";

const ratios = Array.from({ length: 500 }, (_, i) => [1.5, 0.66, 1.33, 5, 0.1][i % 5] as number);
const counts = [120, 1, 379];
const layout = layOut(ratios, counts, {
  width: 1000,
  target: 180,
  header: 56,
  lead: { section: 2, size: 100 },
});
const rows = layout.items.filter((item): item is Row => item.kind === "row");

test("every photo has one place and full rows fill the width", () => {
  expect(rows.reduce((sum, row) => sum + row.widths.length, 0)).toBe(500);
  rows.forEach((row, i) => {
    const width = row.widths.reduce((sum, w) => sum + w, 0) + GAP * (row.widths.length - 1);
    expect(width).toBeLessThanOrEqual(1000);
    if (rows[i + 1]?.section === row.section) expect(width).toBe(1000);
    expect(row.size).toBeLessThanOrEqual(180 + GAP);
  });
});

test("items follow each other without holes", () => {
  let top = 0;
  for (const item of layout.items) {
    expect(item.top).toBe(top);
    top += item.size;
  }
  expect(layout.height).toBe(top);
});

test("finds the row of every photo and the item at a position", () => {
  for (let photo = 0; photo < 500; photo++) {
    const row = layout.items[rowOf(layout.items, photo)] as Row;
    expect(photo).toBeGreaterThanOrEqual(row.start);
    expect(photo).toBeLessThan(row.start + row.widths.length);
  }
  layout.items.forEach((item, i) => expect(itemAt(layout.items, item.top + 1)).toBe(i));
});

test("up and down go to the nearest photo and stop at the ends", () => {
  // The second photo of the next row: the first one is narrow, so its middle is farther.
  const down = neighbour(layout.items, 0, 1);
  expect(down).toBe((rows[1]?.start ?? 0) + 1);
  expect(neighbour(layout.items, down, -1)).toBe(0);
  expect(neighbour(layout.items, 0, -1)).toBe(0);
  expect(neighbour(layout.items, 499, 1)).toBe(499);
});

test("no width yet: nothing to place", () => {
  expect(layOut(ratios, counts, { width: 0, target: 180, header: 56 }).items).toEqual([]);
});
