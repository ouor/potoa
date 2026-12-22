import { toast } from "svelte-sonner";
import { errorWords } from "./errors";

const ID = "only-one";

const inToast = (target: EventTarget | null) =>
  target instanceof Element && target.closest(".toast") !== null;

// The toast will be gone, so the mouse must not take the focus there: the keys go on working.
globalThis.document?.addEventListener("mousedown", (event) => {
  if (inToast(event.target)) event.preventDefault();
});
/** Where the focus was before the keyboard moved it into the toast. */
let before: HTMLElement | null = null;
globalThis.document?.addEventListener("focusin", ({ target, relatedTarget }) => {
  if (!inToast(target) || inToast(relatedTarget)) return;
  before = relatedTarget instanceof HTMLElement ? relatedTarget : null;
});

type Action = { label: string; run: () => void };
let offered: Action | undefined;

/** One line at the bottom. A new one replaces the last. */
export function say(text: string, action?: Action) {
  offered = action;
  toast(text, {
    id: ID,
    duration: action ? 10_000 : 4_000,
    action: action && {
      label: action.label,
      onClick: () => {
        if (before?.isConnected) before.focus();
        before = null;
        action.run();
      },
    },
  });
}

/** Closes the line if it still offers this. */
export function withdraw(action: Action) {
  if (offered === action) toast.dismiss(ID);
}

export function sayError(error: unknown) {
  const { title, help } = errorWords(error);
  say(help ? `${title}. ${help}` : title);
}
