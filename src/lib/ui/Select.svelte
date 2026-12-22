<script lang="ts" generics="Value extends string">
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { Select } from "bits-ui";

  type Props = {
    label: string;
    options: { value: Value; label: string }[];
    value: Value | null;
    onchange: (value: Value) => void;
    /** Shown instead of the label of the value, such as "아마 아니오". */
    text?: string;
    size?: "s" | "l";
    /** The value is only a guess. */
    unsure?: boolean;
    disabled?: boolean;
  };
  let {
    label,
    options,
    value,
    onchange,
    text,
    size = "s",
    unsure = false,
    disabled = false,
  }: Props = $props();

  const shown = $derived(text ?? options.find((option) => option.value === value)?.label ?? "");
  const choose = (next: string) => {
    const option = options.find((candidate) => candidate.value === next);
    if (option) onchange(option.value);
  };
</script>

<Select.Root type="single" bind:value={() => value ?? "", choose} {disabled}>
  <Select.Trigger aria-label={`${label}: ${shown}`}>
    {#snippet child({ props })}
      <button {...props} class={["select", size, { unsure }]}>
        <span class="ellipsis" title={shown}>{shown}</span>
        <ChevronDown size={16} strokeWidth={1.75} />
      </button>
    {/snippet}
  </Select.Trigger>
  <Select.Portal>
    <Select.Content class="menu" sideOffset={4} align="start">
      {#each options as option (option.value)}
        <Select.Item value={option.value} label={option.label} class="menu-item">
          {#snippet children({ selected })}
            {option.label}
            {#if selected}<span class="end"><Check size={16} strokeWidth={2.25} /></span>{/if}
          {/snippet}
        </Select.Item>
      {/each}
    </Select.Content>
  </Select.Portal>
</Select.Root>

<style>
  .select {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    width: 100%;
    height: var(--h-s);
    padding: 0 var(--sp-2) 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-m);
    background: var(--bg);
    text-align: start;
  }

  .select :global(svg) {
    flex: none;
  }

  .l {
    height: var(--h-l);
    padding: 0 var(--sp-3);
    font-size: var(--fs-16);
  }

  .unsure {
    border: 1px dashed var(--unsure);
  }

  .select:hover {
    background: var(--surface-1);
  }

  .select:disabled {
    color: var(--text-3);
    background: var(--surface-2);
  }
</style>
