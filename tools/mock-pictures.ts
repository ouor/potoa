import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import type { Plugin } from "vite";

/**
 * Serves the public COCO photos of `.local` to `pnpm dev:mock` at `/mock-picture/`.
 * The photos are looked up from here upwards, so worktrees share those of the main
 * checkout. Without them every picture answers 404, which shows the "missing" tile.
 */
export function mockPictures(): Plugin {
  let folder = "";
  for (let at = process.cwd(); ; at = dirname(at)) {
    folder = join(at, ".local", "photos", "coco");
    if (existsSync(folder) || at === dirname(at)) break;
  }
  return {
    name: "mock-pictures",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/mock-picture", (request, response) => {
        const url = new URL(request.url ?? "/", "http://localhost");
        const name = /^\/(\d{12})$/.exec(url.pathname)?.[1];
        const file = join(folder, `${name}.jpg`);
        if (!name || !existsSync(file)) {
          response.statusCode = 404;
          response.end();
          return;
        }
        // Like the app: every picture is fetched and decoded on its own.
        response.setHeader("Cache-Control", "no-store");
        const crop = url.searchParams.get("crop")?.split(",").map(Number);
        if (!crop) {
          response.setHeader("Content-Type", "image/jpeg");
          response.setHeader("Content-Length", statSync(file).size);
          createReadStream(file).pipe(response);
          return;
        }
        // x, y and size of a square, then the photo's width and height.
        const [x, y, size, width, height] = crop;
        const data = readFileSync(file).toString("base64");
        response.setHeader("Content-Type", "image/svg+xml");
        response.end(
          `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="${x} ${y} ${size} ${size}">` +
            `<image width="${width}" height="${height}" href="data:image/jpeg;base64,${data}"/></svg>`,
        );
      });
    },
  };
}
