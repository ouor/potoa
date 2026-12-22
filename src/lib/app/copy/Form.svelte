<script lang="ts">
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import {
    CommandError,
    commands,
    type CopyPreview,
    type CopyTarget,
    type ErrorCode,
  } from "$lib/api";
  import { photoCount, sizeText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import Path from "$lib/ui/Path.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { onDestroy, onMount } from "svelte";
  import { copies } from "../copies.svelte";
  import { placeProblem, uploadWords } from "../copy-words";
  import { attempt } from "../library.svelte";
  import LoadProblem from "../LoadProblem.svelte";

  /** How many photos go where, before anything is made. */
  let { target }: { target: CopyTarget } = $props();

  let preview = $state.raw<CopyPreview | null>(null);
  let failure = $state.raw<unknown>(null);
  /** Chosen here. `null`: where the last copy went, or the desktop. */
  let place: string | null = null;
  /** What the user typed. `null`: the name the app suggests. */
  let typed = $state<string | null>(null);
  /** Known only from trying to start. */
  let refused = $state<ErrorCode | null>(null);
  let recounted = $state(false);
  let starting = $state(false);

  let request = 0;
  async function load() {
    const mine = ++request;
    const answer = await commands.previewCopy(target, place, typed);
    if (mine !== request) return;
    refused = null;
    recounted = false;
    failure = answer.status === "error" ? new CommandError(answer.error) : null;
    if (answer.status === "ok") preview = answer.data;
  }

  /** The last count, on its way or done. */
  let loading = Promise.resolve();
  const again = () => (loading = load());
  onMount(again);

  let timer: ReturnType<typeof setTimeout> | undefined;
  function type(text: string) {
    typed = text;
    clearTimeout(timer);
    timer = setTimeout(() => {
      timer = undefined;
      void again();
    }, 250);
  }
  onDestroy(() => {
    clearTimeout(timer);
    request++;
  });

  async function choosePlace() {
    const chosen = await attempt(commands.chooseCopyPlace(preview?.place ?? null));
    if (!chosen) return;
    place = chosen;
    await again();
  }

  const problem = $derived(refused ?? preview?.problem ?? null);
  const uploads = $derived(preview && uploadWords(preview));
  $effect(() => {
    copies.asksUpload = uploads !== null;
    return () => (copies.asksUpload = false);
  });
  const name = $derived(typed ?? preview?.name ?? "");
  const renamed = $derived(typed !== null && preview !== null && preview.name !== typed.trim());

  async function start(event: SubmitEvent) {
    event.preventDefault();
    if (starting) return;
    starting = true;
    const seen = preview;
    // Enter right after typing: what was typed last counts.
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
      void again();
    }
    await loading;
    if (preview?.photos !== seen?.photos || preview?.unsure !== seen?.unsure) {
      // Nobody has seen this number yet.
      recounted = true;
    } else if (preview && !preview.problem && !failure) {
      const error = await copies.start(preview);
      if (error?.code === "stale") {
        await again();
        recounted = true;
      } else if (error) refused = error.code;
    }
    starting = false;
  }
</script>

{#if failure}
  <LoadProblem title="복사할 사진을 확인하지 못했어요" error={failure} onretry={again} />
  <div class="actions">
    <Button onclick={() => (copies.shown = null)}>닫기</Button>
  </div>
{:else}
  <form onsubmit={start}>
    <p class="amount">
      {#if preview}
        <b>사진 {photoCount(preview.photos)}</b>
        <span class="sub">
          {sizeText(preview.bytes)}{preview.unsure > 0
            ? `, 애매한 사진 ${photoCount(preview.unsure)} 포함`
            : ""}
        </span>
      {:else}
        <span class="sub">사진을 세고 있어요</span>
      {/if}
    </p>

    <div class="place">
      <span class="label">복사할 곳</span>
      <div class="chosen">
        <span class="path"><Path path={preview?.place ?? ""} /></span>
        <Button size="s" icon={FolderOpen} onclick={choosePlace}>다른 곳 고르기</Button>
      </div>
    </div>
    {#if problem && preview}
      {const words = $derived(placeProblem(problem, preview))}
      <Notice tone="danger" title={words.title} text={words.text} />
    {:else if uploads}
      <Notice title={uploads.title} text={uploads.text} />
    {/if}

    <TextField
      label="새 폴더 이름"
      bind:value={() => name, type}
      help={renamed ? `만들 폴더: ${preview?.name}` : undefined}
    />

    {#if recounted}
      <Notice title="그사이 바뀐 것이 있어 다시 셌어요" text="확인하고 다시 눌러 주세요" />
    {/if}
    <p class="sub">원본은 그대로 있어요. 사진에 적힌 촬영일과 위치도 함께 복사돼요</p>

    <div class="actions">
      <Button variant="ghost" onclick={() => (copies.shown = null)}>취소</Button>
      <Button
        type="submit"
        variant="primary"
        disabled={!preview || !!preview.problem}
        busy={starting && "복사 준비 중"}
      >
        {preview ? `${photoCount(preview.photos)} 복사하기` : "복사하기"}
      </Button>
    </div>
  </form>
{/if}

<style>
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-4);
  }

  .amount b {
    margin-right: var(--sp-2);
    font-size: var(--fs-16);
  }

  .place {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-1);
  }

  .label {
    font-size: var(--fs-13);
    color: var(--text-2);
  }

  .chosen {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: 32px;
  }

  /* All of it, in as many lines as it takes: the button beside it stays. */
  .path {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .chosen :global(.button) {
    flex: none;
  }
</style>
