<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { Checkbox } from "bits-ui";
  import type { Snippet } from "svelte";

  type Props = {
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    /** A second, smaller line. */
    help?: string;
    children: Snippet;
  };
  let { checked, onchange, disabled = false, help, children }: Props = $props();
</script>

<Checkbox.Root bind:checked={() => checked, onchange} {disabled}>
  {#snippet child({ props })}
    <button {...props} class="option">
      <span class="box"><Check size={14} strokeWidth={3} /></span>
      <span>
        {@render children()}
        {#if help}<span class="meta">{help}</span>{/if}
      </span>
    </button>
  {/snippet}
</Checkbox.Root>

<style>
  .option {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-1) 0;
    border: 0;
    border-radius: var(--r-s);
    background: none;
    text-align: start;
  }

  .box {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    margin-top: 1px;
    border: 1.5px solid var(--line-strong);
    border-radius: 5px;
    background: var(--bg);
    color: transparent;
  }

  .option[data-state="checked"] .box {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .meta {
    display: block;
  }

  .option:disabled {
    color: var(--text-3);
  }
</style>
