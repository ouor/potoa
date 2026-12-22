import { toast } from "svelte-sonner";
import { errorWords } from "./errors";

const ID = "only-one";

/** Where the focus was before it went into the toast, which will be gone. */
let before: HTMLElement | null = null;
globalThis.document?.addEventListener("focusin", ({ target, relatedTarget }) => {
  if (!(target instanceof Element && target.closest(".toast"))) return;
  if (relatedTarget instanceof HTMLElement && !relatedTarget.closest(".toast"))
    before = relatedTarget;
});

/** One line at the bottom. A new one replaces the last. */
export function say(text: string, action?: { label: string; run: () => void }) {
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

export function sayError(error: unknown) {
  const { title, help } = errorWords(error);
  say(help ? `${title}. ${help}` : title);
}
