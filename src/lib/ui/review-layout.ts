/** How many photos fit without scrolling, and how large they are (DESIGN 4.2). */

export const REVIEW_GAP = 8;
export const MOST = 30;
const NARROWEST = 150;
const RATIO = 4 / 3;

export type Fit = { count: number; columns: number; width: number; height: number };

/** The most photos; among equals the largest tiles. `photos` limits what is needed. */
export function bestFit(width: number, height: number, photos = MOST): Fit {
  let best: Fit = { count: 0, columns: 3, width: 0, height: 0 };
  for (let columns = 3; columns <= 10; columns++) {
    const column = Math.floor((width - REVIEW_GAP * (columns - 1)) / columns);
    if (column < NARROWEST && columns > 3) break;
    for (let rows = 1; rows <= 10; rows++) {
      const room = (height - REVIEW_GAP * (rows - 1)) / rows;
      const tall = Math.floor(Math.min(column / RATIO, room));
      // Squeezed a little is fine: the photo is shown whole either way.
      if (tall < column * 0.66) break;
      const count = Math.min(MOST, columns * rows, photos);
      const larger = column * tall > best.width * best.height;
      if (count > best.count || (count === best.count && larger)) {
        best = { count, columns, width: column, height: tall };
      }
    }
  }
  return best;
}

/** For photos that stay although the window became too small for them: smaller tiles. */
export function fitAll(width: number, height: number, photos: number): Fit {
  const fit = bestFit(width, height, photos);
  if (fit.count >= photos) return fit;
  let best = fit;
  for (let columns = 3; columns <= 15; columns++) {
    const rows = Math.ceil(photos / columns);
    const column = Math.floor((width - REVIEW_GAP * (columns - 1)) / columns);
    const tall = Math.floor(Math.min(column / RATIO, (height - REVIEW_GAP * (rows - 1)) / rows));
    const larger = best.count < photos || column * tall > best.width * best.height;
    if (tall > 0 && larger) best = { count: photos, columns, width: column, height: tall };
  }
  return best;
}
