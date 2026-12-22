/** Letter shortcuts stay quiet while the user types or a dialog or menu is open. */
export function isTyping(event: KeyboardEvent): boolean {
  if (event.isComposing) return true;
  const target = event.target;
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest("input:not([type=checkbox]), textarea, select, [contenteditable]"))
    return true;
  return (
    document.querySelector("[role=dialog], [role=alertdialog], [role=menu], [role=listbox]") !==
    null
  );
}

/** Which of three answers the keys 1, 2 and 3 choose. Holding a key down answers once. */
export function answerKey(event: KeyboardEvent): 1 | 2 | 3 | null {
  if (event.defaultPrevented || event.repeat || event.isComposing) return null;
  if (event.ctrlKey || event.altKey || event.metaKey) return null;
  const key = Number(/^(?:Digit|Numpad)([123])$/.exec(event.code)?.[1]);
  return key === 1 || key === 2 || key === 3 ? key : null;
}

/** The key by its place, so that it also works with a Korean input method. */
export function letter(event: KeyboardEvent): string | null {
  if (event.ctrlKey || event.altKey || event.metaKey) return null;
  return /^Key([A-Z])$/.exec(event.code)?.[1] ?? null;
}
