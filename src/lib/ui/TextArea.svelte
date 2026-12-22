<script lang="ts">
  import type { HTMLTextareaAttributes } from "svelte/elements";

  type Props = Omit<HTMLTextareaAttributes, "value"> & {
    label?: string;
    value: string;
    error?: string | null;
    help?: string;
  };
  let { label, value = $bindable(), error, help, ...rest }: Props = $props();
  const id = $props.id();
</script>

<div class="field">
  {#if label}<label for={id}>{label}</label>{/if}
  <textarea
    {id}
    rows="2"
    spellcheck="false"
    {...rest}
    bind:value
    class={{ bad: error }}
    aria-invalid={error ? true : undefined}
    aria-describedby={error || help ? `${id}-note` : undefined}></textarea>
  {#if error || help}
    <span id="{id}-note" class={error ? "error" : "meta"}>{error || help}</span>
  {/if}
</div>

<style>
  .field {
    display: grid;
    gap: 6px;
  }

  label {
    font-weight: var(--fw-medium);
  }

  textarea {
    width: 100%;
    padding: 9px var(--sp-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-m);
    background: var(--bg);
    resize: vertical;
  }

  textarea:focus-visible {
    border-color: var(--accent);
    outline: 0;
    box-shadow: 0 0 0 1px var(--accent);
  }

  textarea:read-only {
    border-color: var(--line);
    background: var(--surface-1);
  }

  .bad {
    border-color: var(--danger);
  }

  .error {
    color: var(--danger);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
  }
</style>
