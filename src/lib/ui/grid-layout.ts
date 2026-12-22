/** Places photos in rows of one width, keeping their ratios (DESIGN 4.1). */

export const GAP = 4;
/** Wider or narrower photos are cut to these. */
const MAX_RATIO = 3;
const MIN_RATIO = 1 / 3;

export type Row = {
  kind: "row";
  section: number;
  top: number;
  size: number;
  /** Index of the first photo, in the whole grid. */
  start: number;
  widths: number[];
};
export type Header = { kind: "header" | "lead"; section: number; top: number; size: number };
export type Item = Row | Header;

export type GridLayout = {
  items: Item[];
  sections: { top: number; size: number; start: number; count: number; header: number }[];
  height: number;
};

type Options = {
  width: number;
  /** Rows come out near this height. */
  target: number;
  header: number;
  /** Something of this height above the header of one section. */
  lead?: { section: number; size: number } | null;
};

export function layOut(ratios: number[], counts: number[], options: Options): GridLayout {
  const { width, target, header, lead } = options;
  const items: Item[] = [];
  const sections: GridLayout["sections"] = [];
  let top = 0;
  let start = 0;
  if (width <= 0) return { items, sections, height: 0 };

  const put = (item: Item) => {
    items.push(item);
    top += item.size;
  };

  counts.forEach((count, section) => {
    if (lead?.section === section) put({ kind: "lead", section, top, size: lead.size });
    const sectionTop = top;
    put({ kind: "header", section, top, size: header });

    let first = start;
    let row: number[] = [];
    let sum = 0;
    const end = start + count;
    const close = (isLast: boolean) => {
      const space = width - GAP * (row.length - 1);
      let height = space / sum;
      // The last row keeps the usual height instead of growing to fill the width.
      const loose = isLast && height > target;
      if (loose) height = target;
      const widths = row.map((ratio) => Math.floor(height * ratio));
      if (!loose) {
        const used = widths.reduce((total, w) => total + w, 0);
        widths[widths.length - 1] = (widths.at(-1) ?? 0) + space - used;
      }
      put({ kind: "row", section, top, size: Math.round(height) + GAP, start: first, widths });
      first += row.length;
      row = [];
      sum = 0;
    };
    for (let i = start; i < end; i++) {
      const ratio = Math.min(MAX_RATIO, Math.max(MIN_RATIO, ratios[i] ?? 1));
      row.push(ratio);
      sum += ratio;
      if ((width - GAP * (row.length - 1)) / sum <= target) close(false);
    }
    if (row.length > 0) close(true);
    sections.push({ top: sectionTop, size: top - sectionTop, start, count, header });
    start = end;
  });
  return { items, sections, height: top };
}

/** The row that holds a photo, by binary search. -1: none. */
export function rowOf(items: Item[], photo: number): number {
  let low = 0;
  let high = items.length - 1;
  let found = -1;
  while (low <= high) {
    let middle = (low + high) >> 1;
    // Headers have no photos: look at the next row instead.
    let probe = middle;
    while (probe <= high && items[probe]?.kind !== "row") probe++;
    const row = items[probe];
    if (probe > high || row?.kind !== "row" || row.start > photo) {
      high = middle - 1;
    } else {
      found = probe;
      middle = probe;
      low = middle + 1;
    }
  }
  return found;
}

/** The item at a scroll position. */
export function itemAt(items: Item[], offset: number): number {
  let low = 0;
  let high = items.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if ((items[middle]?.top ?? 0) <= offset) low = middle;
    else high = middle - 1;
  }
  return low;
}

/** The photo above (-1) or below (1) whose middle is nearest. */
export function neighbour(items: Item[], photo: number, step: -1 | 1): number {
  const from = rowOf(items, photo);
  const row = items[from];
  if (row?.kind !== "row") return photo;
  const middleOf = (widths: number[], index: number) =>
    widths.slice(0, index).reduce((sum, w) => sum + w + GAP, 0) + (widths[index] ?? 0) / 2;
  const middle = middleOf(row.widths, photo - row.start);
  for (let i = from + step; i >= 0 && i < items.length; i += step) {
    const next = items[i];
    if (next?.kind !== "row") continue;
    const distances = next.widths.map((_, k) => Math.abs(middleOf(next.widths, k) - middle));
    return next.start + distances.indexOf(Math.min(...distances));
  }
  return photo;
}
