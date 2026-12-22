<script lang="ts">
  import { Button } from "bits-ui";
  import type { Component, Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & {
    /** `write` only for buttons that change the user's files. */
    variant?: "primary" | "secondary" | "ghost" | "write" | "danger-outline" | "danger";
    size?: "s" | "m" | "l";
    icon?: Component<{ size?: number; strokeWidth?: number }>;
    /** While set, the button waits and says this instead, such as "저장하는 중". */
    busy?: string | false | null;
    ref?: HTMLElement | null;
    children: Snippet;
  };

  let {
    variant = "secondary",
    size = "m",
    icon: Icon,
    busy,
    ref = $bindable(null),
    children,
    disabled,
    ...rest
  }: Props = $props();
</script>

<Button.Root
  bind:ref
  type="button"
  {...rest}
  disabled={disabled || !!busy}
  class={["button", variant, size, rest.class]}
>
  <!-- Both texts share one place, so the width stays the same while waiting. -->
  <span class={["content", { hidden: busy }]}>
    {#if Icon}<Icon size={size === "s" ? 16 : 18} strokeWidth={1.75} />{/if}
    {@render children()}
  </span>
  {#if busy}<span class="content">{busy}</span>{/if}
</Button.Root>

<style>
  :global(.button) {
    display: inline-grid;
    place-items: center;
    flex: none;
    height: var(--h-m);
    padding: 0 14px;
    border: 1px solid transparent;
    border-radius: var(--r-m);
    background: var(--surface-2);
    color: var(--text);
    font-weight: var(--fw-medium);
    white-space: nowrap;
    transition:
      background-color var(--t-fast) var(--ease),
      transform var(--t-fast) var(--ease);
  }

  .content {
    grid-area: 1 / 1;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .hidden {
    visibility: hidden;
  }

  :global(.button:hover) {
    background: var(--surface-3);
  }

  :global(.button:active) {
    transform: scale(0.98);
  }

  :global(.button.s) {
    height: var(--h-s);
    padding: 0 10px;
    font-size: var(--fs-13);
  }

  :global(.button.l) {
    height: var(--h-l);
    padding: 0 20px;
    font-size: var(--fs-16);
    font-weight: var(--fw-strong);
  }

  :global(.button.primary) {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: var(--fw-strong);
  }

  :global(.button.primary:hover) {
    background: var(--accent-hover);
  }

  :global(.button.ghost) {
    background: none;
    color: var(--text-2);
  }

  :global(.button.ghost:hover) {
    background: var(--surface-2);
  }

  :global(.button.write) {
    background: var(--write);
    color: var(--on-write);
    font-weight: var(--fw-strong);
  }

  :global(.button.write:hover) {
    background: var(--write-hover);
  }

  :global(.button.danger-outline) {
    border-color: var(--danger);
    background: none;
    color: var(--danger);
  }

  :global(.button.danger-outline:hover) {
    background: var(--danger-soft);
  }

  :global(.button.danger) {
    background: var(--danger);
    color: var(--on-danger);
    font-weight: var(--fw-strong);
  }

  :global(.button.danger:hover) {
    background: var(--danger-hover);
  }

  :global(.button:disabled) {
    border-color: transparent;
    background: var(--surface-2);
    color: var(--text-3);
    transform: none;
  }
</style>
