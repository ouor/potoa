<script lang="ts" generics="Value extends string">
  import { Tabs } from "bits-ui";
  import type { Snippet } from "svelte";

  type Props = {
    label: string;
    tabs: { value: Value; label: string; count?: string }[];
    value: Value;
    onchange: (value: Value) => void;
    /** The content of the chosen tab. */
    children: Snippet;
  };
  let { label, tabs, value, onchange, children }: Props = $props();
  const choose = (next: string) => {
    const tab = tabs.find((candidate) => candidate.value === next);
    if (tab) onchange(tab.value);
  };
</script>

<Tabs.Root bind:value={() => value, choose} class="tabs">
  <Tabs.List class="tab-list" aria-label={label}>
    {#each tabs as tab (tab.value)}
      <Tabs.Trigger value={tab.value} class="tab">
        {tab.label}
        {#if tab.count}<span class="count">{tab.count}</span>{/if}
      </Tabs.Trigger>
    {/each}
  </Tabs.List>
  <Tabs.Content {value} class="tab-content">{@render children()}</Tabs.Content>
</Tabs.Root>

<style>
  :global(.tabs) {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }

  :global(.tab-list) {
    display: flex;
    gap: var(--sp-6);
    padding: 0 var(--page-x);
    border-bottom: 1px solid var(--line);
  }

  :global(.tab) {
    margin-bottom: -1px;
    padding: 0 0 10px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--text-2);
    font-weight: var(--fw-medium);
    white-space: nowrap;
  }

  :global(.tab[data-state="active"]) {
    border-color: var(--text);
    color: var(--text);
    font-weight: var(--fw-strong);
  }

  .count {
    margin-left: var(--sp-1);
    color: var(--text-3);
    font-weight: var(--fw-normal);
  }

  :global(.tab-content) {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
</style>
