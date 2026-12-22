<script lang="ts">
  import Folder from "@lucide/svelte/icons/folder";
  import type { SectionKind } from "$lib/api";
  import { photoCount } from "$lib/text";
  import type { Snippet } from "svelte";

  type Props = {
    kind: SectionKind;
    count: number;
    /** Part of `count` that is unsure. */
    unsure?: number;
    /** All photos of the month have a post date. */
    posted?: boolean;
    actions?: Snippet;
  };
  let { kind, count, unsure = 0, posted = false, actions }: Props = $props();

  const title = $derived(
    kind.type === "undatedFolder"
      ? kind.relativePath
      : kind.type === "monthUnknown"
        ? `${kind.year}년 · 월 모름`
        : `${kind.year}년 ${kind.month}월`,
  );
</script>

{#if kind.type === "undatedFolder"}
  <Folder size={16} strokeWidth={1.75} />
  <b class="ellipsis" {title}>{title}</b>
{:else}
  <h3>{title}{posted ? " · 게시일" : ""}</h3>
{/if}
<span class="meta count">
  {[
    count > unsure || unsure === 0 ? photoCount(count - unsure) : "",
    unsure > 0 ? `애매 ${photoCount(unsure)}` : "",
  ]
    .filter(Boolean)
    .join(" + ")}
</span>
{#if actions}<span class="actions">{@render actions()}</span>{/if}

<style>
  .count {
    flex: none;
  }

  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-3);
    margin-left: auto;
  }
</style>
