/**
 * The only door to Rust. Screens import `commands`, `onAppEvent` and types from here and
 * never from `@tauri-apps/*` (ESLint checks it).
 */
import { commands as real, events, type AppError, type AppEvent } from "./bindings";

export type * from "./bindings";

const mocked = import.meta.env.MODE === "mock";

const mock = mocked ? await import("./mock") : null;

type Commands = typeof real;
const source: Commands = mock?.mockCommands ?? real;

/**
 * What a command throws, such as a lost connection to Rust, becomes an `internal` error:
 * whoever waits for the answer always gets one. The version is the only plain answer.
 */
function answering<Name extends keyof Commands>(name: Name): Commands[Name] {
  const run = source[name] as (...args: unknown[]) => Promise<Outcome<unknown>>;
  if (name === "getAppVersion") return source[name];
  const answer = async (...args: unknown[]): Promise<Outcome<unknown>> => {
    try {
      const result = await run(...args);
      return result.status === "ok" ? result : { ...result, error: toAppError(result.error) };
    } catch (error) {
      const detail = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
      return { status: "error", error: { code: "internal", detail, field: null, shortage: null } };
    }
  };
  return answer as unknown as Commands[Name];
}
export const commands = Object.fromEntries(
  (Object.keys(real) as (keyof Commands)[]).map((name) => [name, answering(name)]),
) as Commands;

/** Thrown by {@link unwrap}. Choose the words by `error.code`; `detail` is for the log. */
export class CommandError extends Error {
  constructor(readonly error: AppError) {
    super(`${error.code}: ${error.detail}`);
  }
}

export type Outcome<T> = { status: "ok"; data: T } | { status: "error"; error: AppError };

/** Tauri itself refuses arguments it cannot read, such as "2023-13", with plain text. */
function toAppError(error: AppError | string): AppError {
  if (typeof error !== "string") return error;
  return { code: "invalidInput", detail: error, field: null, shortage: null };
}

/** The data of a command, or a {@link CommandError}. For `{#await}` and loaders. */
export async function unwrap<T>(outcome: Promise<Outcome<T>>): Promise<T> {
  const result = await outcome;
  if (result.status === "error") throw new CommandError(result.error);
  return result.data;
}

/** Calls `listener` until the returned function is called. */
export function onAppEvent(listener: (event: AppEvent) => void): () => void {
  if (mock) return mock.onMockEvent(listener);
  const stop = events.appEvent.listen(({ payload }) => listener(payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Address for `<img>`. Pictures come by id only; the UI never handles their bytes. */
export function pictureUrl(kind: "tile" | "full" | "face", id: number): string {
  return mock?.mockPictureUrl(kind, id) ?? `http://photo.localhost/${kind}/${id}`;
}
