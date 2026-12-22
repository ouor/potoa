<script lang="ts">
  import AtSign from "@lucide/svelte/icons/at-sign";
  import Calendar from "@lucide/svelte/icons/calendar";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import Tag from "@lucide/svelte/icons/tag";
  import User from "@lucide/svelte/icons/user";
  import X from "@lucide/svelte/icons/x";
  import type { SearchQuery } from "$lib/api";
  import type { Condition } from "$lib/app/query";
  import { DropdownMenu } from "bits-ui";

  type Props = {
    condition: Condition;
    onchange: (query: SearchQuery) => void;
    /** Arrow keys and deleting are handled by the search bar. */
    onkeydown?: (event: KeyboardEvent) => void;
  };
  let { condition, onchange, onkeydown }: Props = $props();

  const icons = { person: User, value: Tag, place: MapPin, account: AtSign, date: Calendar };
  const Icon = $derived(icons[condition.kind]);
</script>

<span class="chip">
  {#if condition.opposite}
    {const opposite = $derived(condition.opposite)}
    <DropdownMenu.Root>
      <DropdownMenu.Trigger>
        {#snippet child({ props })}
          <button {...props} class="name" data-chip onkeydowncapture={onkeydown}>
            <Icon size={16} strokeWidth={1.75} />{condition.label}
            <ChevronDown size={16} strokeWidth={1.75} class="arrow" />
          </button>
        {/snippet}
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content class="menu" sideOffset={6} align="start">
          <DropdownMenu.Item class="menu-item">
            {condition.label}<span class="end"><Check size={16} strokeWidth={2.25} /></span>
          </DropdownMenu.Item>
          <DropdownMenu.Item class="menu-item" onSelect={() => onchange(opposite.query)}>
            {opposite.label}
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  {:else}
    <button type="button" class="name fixed" data-chip {onkeydown}>
      <Icon size={16} strokeWidth={1.75} />{condition.label}
    </button>
  {/if}
  <button
    type="button"
    class="remove"
    tabindex="-1"
    aria-label="{condition.label} 빼기"
    onclick={() => onchange(condition.without)}
  >
    <X size={16} strokeWidth={1.75} />
  </button>
</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    height: 32px;
    border-radius: var(--r-s);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    white-space: nowrap;
  }

  button {
    display: inline-flex;
    align-items: center;
    height: 32px;
    border: 0;
    border-radius: var(--r-s);
    background: none;
  }

  .name {
    gap: 6px;
    padding: 0 2px 0 10px;
    font-weight: var(--fw-strong);
  }

  .name :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .name :global(svg.arrow) {
    color: var(--text-2);
  }

  .fixed {
    cursor: default;
  }

  .remove {
    justify-content: center;
    width: 28px;
    padding: 0;
    color: var(--text-2);
  }

  .remove:hover {
    color: var(--text);
    background: var(--surface-2);
  }
</style>
