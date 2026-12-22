<script lang="ts" generics="Value extends string">
  import { ToggleGroup } from "bits-ui";

  type Props = {
    label: string;
    options: { value: Value; label: string }[];
    value: Value;
    onchange: (value: Value) => void;
    /** `plain`: only the chosen one has a background, for a row of filters. */
    look?: "segmented" | "plain";
  };
  let { label, options, value, onchange, look = "segmented" }: Props = $props();

  // One is always chosen: pressing it again changes nothing.
  const choose = (next: string) => {
    const option = options.find((candidate) => candidate.value === next);
    if (option) onchange(option.value);
  };
</script>

<ToggleGroup.Root
  type="single"
  bind:value={() => value, choose}
  aria-label={label}
  class={["segmented", look]}
>
  {#each options as option (option.value)}
    <ToggleGroup.Item value={option.value} class="segment">{option.label}</ToggleGroup.Item>
  {/each}
</ToggleGroup.Root>

<style>
  :global(.segmented) {
    display: inline-flex;
    flex: none;
    gap: 2px;
    padding: 3px;
    border-radius: var(--r-m);
    background: var(--surface-2);
  }

  :global(.segment) {
    height: 30px;
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--text-2);
    font-weight: var(--fw-medium);
    white-space: nowrap;
  }

  :global(.segment:hover) {
    color: var(--text);
  }

  :global(.segment[data-state="on"]) {
    background: var(--raised);
    box-shadow: var(--shadow-1);
    color: var(--text);
    font-weight: var(--fw-strong);
  }

  :global(:root[data-theme="dark"] .segment[data-state="on"]) {
    background: var(--surface-3);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme="light"]) .segment[data-state="on"]) {
      background: var(--surface-3);
    }
  }

  :global(.segmented.plain) {
    flex-wrap: wrap;
    padding: 0;
    background: none;
  }

  :global(.plain > .segment) {
    height: 28px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-s);
    font-size: var(--fs-13);
    font-weight: var(--fw-normal);
  }

  :global(.plain > .segment[data-state="on"]) {
    background: var(--surface-2);
    box-shadow: none;
  }
</style>
