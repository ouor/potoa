/**
 * The only door to Rust. Screens import `commands`, `onAppEvent` and types from here and
 * never from `@tauri-apps/*` (ESLint checks it).
 */
import { commands as real, events, type AppError, type AppEvent } from "./bindings";

export type * from "./bindings";

const mocked = import.meta.env.MODE === "mock";

export const commands: typeof real = mocked ? (await import("./mock")).mockCommands : real;

/** Thrown by {@link unwrap}. Choose the words by `error.code`; `detail` is for the log. */
export class CommandError extends Error {
  constructor(readonly error: AppError) {
    super(`${error.code}: ${error.detail}`);
  }
}

type Outcome<T> = { status: "ok"; data: T } | { status: "error"; error: AppError };

/** Tauri itself refuses arguments it cannot read, such as "2023-13", with plain text. */
function toAppError(error: AppError | string): AppError {
  if (typeof error !== "string") return error;
  return { code: "invalidInput", detail: error, field: null };
}

/** The data of a command, or a {@link CommandError}. For `{#await}` and loaders. */
export async function unwrap<T>(outcome: Promise<Outcome<T>>): Promise<T> {
  const result = await outcome;
  if (result.status === "error") throw new CommandError(toAppError(result.error));
  return result.data;
}

/** Calls `listener` until the returned function is called. */
export function onAppEvent(listener: (event: AppEvent) => void): () => void {
  if (mocked) return () => undefined;
  const stop = events.appEvent.listen(({ payload }) => listener(payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Address for `<img>`. Pictures come by id only; the UI never handles their bytes. */
export function pictureUrl(kind: "tile" | "full" | "face", id: number): string {
  return `http://photo.localhost/${kind}/${id}`;
}
