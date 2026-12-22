<script lang="ts" generics="File extends BlockedFile">
  import { commands, type BlockedFile } from "$lib/api";
  import { attempt, library } from "$lib/app/library.svelte";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import { hintsFor, reasonText } from "$lib/app/save-words";
  import { count, pathInFolder } from "$lib/text";
  import { createVirtualizer } from "@tanstack/svelte-virtual";
  import { untrack, type Snippet } from "svelte";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import IconButton from "./IconButton.svelte";
  import LinkButton from "./LinkButton.svelte";

  /** Files with the reason for each: the first few, and all of them in a dialog. */
  type Props = {
    files: File[];
    /** Heads the table and the dialog, such as "저장하지 못한 파일". */
    title: string;
    /** 0: only the button that opens the dialog. */
    first?: number;
    reason?: (file: File) => string;
    /** What the user can do about them. */
    hints?: (files: File[]) => string[];
    /** More buttons for each file, after the one that shows it in Explorer. */
    actions?: Snippet<[File]>;
  };
  let {
    files,
    title,
    first = 4,
    reason = ({ code }) => reasonText(code),
    hints = hintsFor,
    actions,
  }: Props = $props();

  let open = $state(false);
  let viewport = $state<HTMLDivElement | null>(null);
  const ROW = 44;
  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => viewport,
    estimateSize: () => ROW,
    overscan: 6,
  });
  $effect(() => {
    const shown = viewport ? files.length : 0;
    untrack(() => $virtualizer.setOptions({ count: shown }));
  });

  const nameOf = (file: File) => pathInFolder(file.path, library.folders ?? []);
</script>

{#if first > 0 && files.length > 0}
  <table>
    <thead>
      <tr>
        <th>{title}</th><th>이유</th><th></th>
      </tr>
    </thead>
    <tbody>
      {#each files.slice(0, first) as file (file.path)}
        <tr>
          <td title={file.path}>{nameOf(file)}</td>
          <td>{reason(file)}</td>
          <td>{@render buttons(file)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{/if}
{#if files.length > first}
  {#if first > 0}
    <p class="more">
      <LinkButton onclick={() => (open = true)}>
        {count(files.length - first)}개 더 보기
      </LinkButton>
    </p>
  {:else}
    <LinkButton onclick={() => (open = true)}>목록 보기</LinkButton>
  {/if}
{/if}

{#snippet buttons(file: File)}
  {const { file: id } = $derived(file)}
  <div class="buttons">
    {#if typeof id === "number"}
      <IconButton
        icon={FolderOpen}
        label="탐색기에서 보기"
        size="s"
        quiet
        onclick={() => attempt(commands.showInExplorer(id))}
      />
    {/if}
    {@render actions?.(file)}
  </div>
{/snippet}

{#snippet close()}
  <Button onclick={() => (open = false)}>닫기</Button>
{/snippet}

<Dialog
  {open}
  onclose={() => (open = false)}
  title="{title} {count(files.length)}개"
  wide
  actions={close}
>
  {const help = $derived(hints(files))}
  {#if help.length > 0}
    <ul class="sub">
      {#each help as hint (hint)}<li>{hint}</li>{/each}
    </ul>
  {/if}
  <!-- Reached with the keyboard, to scroll it. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="all" bind:this={viewport} tabindex="0" role="group" aria-label={title}>
    <div class="rows" style:height="{files.length * ROW}px">
      {#each $virtualizer.getVirtualItems() as { index, start } (index)}
        {const file = $derived(files[index])}
        {#if file}
          <div class="row" style:transform="translateY({start}px)">
            <span class="ellipsis" title={file.path}>{nameOf(file)}</span>
            <span class="sub">{reason(file)}</span>
            {@render buttons(file)}
          </div>
        {/if}
      {/each}
    </div>
  </div>
</Dialog>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
  }

  th {
    padding: var(--sp-2) 0;
    color: var(--text-3);
    font-size: var(--fs-13);
    font-weight: var(--fw-normal);
    text-align: start;
  }

  .more {
    padding-top: var(--sp-3);
  }

  td {
    padding: 11px var(--sp-4) 11px 0;
    overflow-wrap: anywhere;
  }

  tr {
    border-bottom: 1px solid var(--line);
  }

  :is(td, th):nth-child(2) {
    width: 40%;
    padding-right: 0;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--sp-1);
  }

  td:has(.buttons) {
    padding-block: 5px;
    padding-right: 0;
  }

  .all {
    overflow: auto;
    height: 308px;
    border-block: 1px solid var(--line);
  }

  .rows {
    position: relative;
  }

  .row {
    position: absolute;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: var(--sp-4);
    width: 100%;
    height: 44px;
    padding-right: var(--sp-3);
    border-bottom: 1px solid var(--line);
  }
</style>
