<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Component } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import Kbd from "./Kbd.svelte";

  type Props = HTMLButtonAttributes & {
    icon: Component<{ size?: number; strokeWidth?: number }>;
    /** Read aloud and shown as the tooltip. */
    label: string;
    shortcut?: string;
    size?: "s" | "m" | "l";
    /** Without a background until the pointer is on it. */
    quiet?: boolean;
  };

  let { icon: Icon, label, shortcut, size = "m", quiet = false, ...rest }: Props = $props();
</script>

<Tooltip.Root>
  <Tooltip.Trigger>
    {#snippet child({ props })}
      <button
        type="button"
        {...props}
        {...rest}
        class={["icon-button", size, { quiet }, rest.class]}
        aria-label={label}
      >
        <Icon size={size === "s" ? 16 : 18} strokeWidth={1.75} />
      </button>
    {/snippet}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content sideOffset={6}>
      {#snippet child({ wrapperProps, props, open })}
        {#if open}
          <div {...wrapperProps}>
            <div {...props} class="tooltip">
              {label}
              {#if shortcut}<Kbd>{shortcut}</Kbd>{/if}
            </div>
          </div>
        {/if}
      {/snippet}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>

<style>
  .icon-button {
    display: grid;
    place-items: center;
    flex: none;
    width: var(--h-m);
    height: var(--h-m);
    padding: 0;
    border: 0;
    border-radius: var(--r-m);
    background: var(--surface-2);
    transition: background-color var(--t-fast) var(--ease);
  }

  .s {
    width: var(--h-s);
    height: var(--h-s);
  }

  .l {
    width: var(--h-l);
    height: var(--h-l);
  }

  .quiet {
    background: none;
    color: var(--text-2);
  }

  .icon-button:hover {
    background: var(--surface-3);
  }

  .icon-button:disabled {
    color: var(--text-3);
    opacity: 0.5;
  }

  .tooltip {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    z-index: var(--z-toast);
    padding: 6px 10px;
    border-radius: var(--r-s);
    background: var(--raised);
    box-shadow: var(--shadow-2);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
  }
</style>
