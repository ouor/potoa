<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import type { Tag, TagValue } from "$lib/api";
  import { library } from "$lib/app/library.svelte";
  import { DropdownMenu } from "bits-ui";
  import type { Snippet } from "svelte";

  /** First the tag, then its value. */
  type Props = {
    onpick: (tag: Tag, value: TagValue) => void;
    trigger: Snippet<[props: Record<string, unknown>]>;
  };
  let { onpick, trigger }: Props = $props();
  const tags = $derived(library.tags.filter((tag) => tag.enabled && !tag.draft));
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}{@render trigger(props)}{/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="menu" sideOffset={6} collisionPadding={12}>
      {#each tags as tag (tag.id)}
        <DropdownMenu.Sub>
          <DropdownMenu.SubTrigger class="menu-item">
            {tag.name}
            <span class="end"><ChevronRight size={16} strokeWidth={1.75} /></span>
          </DropdownMenu.SubTrigger>
          <DropdownMenu.SubContent class="menu" sideOffset={4} collisionPadding={12}>
            {#each tag.values as value (value.id)}
              <DropdownMenu.Item class="menu-item" onSelect={() => onpick(tag, value)}>
                {value.label}
              </DropdownMenu.Item>
            {/each}
          </DropdownMenu.SubContent>
        </DropdownMenu.Sub>
      {:else}
        <p class="menu-title">켜 둔 태그가 없어요</p>
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
