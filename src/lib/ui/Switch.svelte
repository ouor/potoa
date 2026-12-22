<script lang="ts">
  import { Switch } from "bits-ui";
  import type { Snippet } from "svelte";

  type Props = {
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    /** For a switch without visible text. */
    label?: string;
    children?: Snippet;
  };
  let { checked, onchange, disabled = false, label, children }: Props = $props();
</script>

<Switch.Root bind:checked={() => checked, onchange} {disabled} aria-label={label}>
  {#snippet child({ props })}
    <button {...props} class="switch">
      <span class="track"><Switch.Thumb /></span>
      {@render children?.()}
    </button>
  {/snippet}
</Switch.Root>

<style>
  .switch {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: var(--sp-1) 0;
    border: 0;
    border-radius: var(--r-s);
    background: none;
    font-weight: var(--fw-medium);
    text-align: start;
  }

  .track {
    display: flex;
    align-items: center;
    flex: none;
    width: 40px;
    height: 24px;
    padding: 0 3px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    transition: background-color var(--t-fast) var(--ease);
  }

  .track > :global([data-switch-thumb]) {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--line-strong);
    transition: translate var(--t-fast) var(--ease);
  }

  .switch[data-state="checked"] .track {
    border-color: var(--accent);
    background: var(--accent);
  }

  .switch[data-state="checked"] .track > :global([data-switch-thumb]) {
    width: 16px;
    height: 16px;
    background: var(--on-accent);
    translate: 16px;
  }

  .switch:disabled {
    color: var(--text-3);
  }

  .switch:disabled .track {
    opacity: 0.6;
  }
</style>
