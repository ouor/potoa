<script lang="ts">
  import { Dialog } from "bits-ui";
  import type { Snippet } from "svelte";

  type Props = {
    open: boolean;
    onclose: () => void;
    title: string;
    /** Wider than 480, for lists. */
    wide?: boolean;
    children: Snippet;
    /** On the right at the bottom; the main one last. */
    actions?: Snippet;
    /** What gets the focus first, when not the first control. */
    focus?: () => HTMLElement | null | undefined;
  };
  let { open, onclose, title, wide = false, children, actions, focus }: Props = $props();
</script>

<Dialog.Root bind:open={() => open, (next) => next || onclose()}>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim" />
    <Dialog.Content
      class={["dialog", { wide }]}
      onOpenAutoFocus={(event) => {
        const target = focus?.();
        if (!target) return;
        event.preventDefault();
        target.focus();
      }}
    >
      <Dialog.Title level={2}>{title}</Dialog.Title>
      {@render children()}
      {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.scrim) {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    background: var(--scrim);
    animation: fade-in var(--t-slow) var(--ease);
  }

  :global(.dialog) {
    position: fixed;
    top: 50%;
    left: 50%;
    z-index: var(--z-dialog);
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    width: 480px;
    max-width: calc(100vw - 48px);
    max-height: calc(100vh - 48px);
    overflow: auto;
    padding: var(--sp-6);
    border-radius: var(--r-xl);
    background: var(--raised);
    box-shadow: var(--shadow-2);
    translate: -50% -50%;
    outline: 0;
    animation: fade-in var(--t-slow) var(--ease);
  }

  :global(.dialog [data-dialog-title]) {
    font-size: var(--fs-20);
    line-height: var(--lh-20);
    font-weight: var(--fw-strong);
  }

  :global(.dialog.wide) {
    width: 720px;
  }

  :global(.dialog .actions) {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding-top: var(--sp-2);
  }

  @keyframes -global-fade-in {
    from {
      opacity: 0;
    }
  }
</style>
