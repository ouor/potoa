import { vi } from "vitest";

/** jsdom lays nothing out: gives every element this size, so that grids draw their photos. */
export function giveSize(width = 1200, height = 800) {
  const sizes = {
    clientWidth: width,
    offsetWidth: width,
    clientHeight: height,
    offsetHeight: height,
  };
  for (const [name, size] of Object.entries(sizes)) {
    Object.defineProperty(HTMLElement.prototype, name, { configurable: true, get: () => size });
  }
  const box = [{ inlineSize: width, blockSize: height }];
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(private tell: (entries: unknown[], observer: unknown) => void) {}
      observe(target: Element) {
        const entry = { target, contentRect: { width, height }, borderBoxSize: box };
        queueMicrotask(() => this.tell([entry], this));
      }
      unobserve() {}
      disconnect() {}
    },
  );
  Element.prototype.scrollIntoView = () => {};
}
