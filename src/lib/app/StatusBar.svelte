<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Lock from "@lucide/svelte/icons/lock";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { commands } from "$lib/api";
  import Button from "$lib/ui/Button.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import { hasButtons } from "./controls.svelte";
  import { copies } from "./copies.svelte";
  import { announcement, jobWords } from "./job-words";
  import { attempt, library } from "./library.svelte";
  import { navigation } from "./navigation.svelte";

  const job = $derived(library.jobs?.jobs[0]);
  const words = $derived(library.jobs && jobWords(library.jobs, library.folders));

  const writes = $derived(job?.kind === "save" || job?.kind === "restore");

  /** The detail view lies above the screen and its buttons. */
  const elsewhere = $derived(!!job && hasButtons(job.kind) && !navigation.viewer);

  async function act() {
    if (!job || !words) return;
    // As it was when pressed: an event may turn it around before the answer comes.
    const { id, kind } = job;
    const { action } = words;
    if (action === "pause") await attempt(commands.pauseJob(id));
    else if (action === "resume") await attempt(commands.resumeJob(id, "normal"));
    else if (action !== "help") return;
    else if (kind === "copy") await copies.showJob(id);
    else navigation.open(writes ? "save" : "jobs");
  }
</script>

<footer>
  {#if words}
    {#if words.look === "plain"}
      <span class="sub">{words.title}</span>
    {:else}
      <button
        class={["open", words.look]}
        title="작업 현황 열기"
        onclick={() => navigation.open("jobs")}
      >
        {#if words.look === "problem"}<TriangleAlert size={16} strokeWidth={1.75} />{/if}
        {#if words.look === "done"}
          <Check size={16} strokeWidth={1.75} />{words.title}
        {:else}
          <b>{words.title}</b>
        {/if}
        {#if words.bar && job?.total}
          <span class="bar">
            <ProgressBar value={job.done} max={job.total} label={words.title} />
          </span>
        {/if}
        {#if words.progress}<span class="progress">{words.progress}</span>{/if}
        {#if words.left}<span class="sub">{words.left}</span>{/if}
      </button>
      {#if words.action && !elsewhere}
        <Button
          size="s"
          variant={words.action === "pause" ? "ghost" : "secondary"}
          icon={words.action === "pause" ? Pause : words.action === "resume" ? Play : undefined}
          onclick={act}
        >
          {words.actionLabel}
        </Button>
      {/if}
    {/if}
  {/if}
  {#if !copies.mayUpload}
    <span class="private">
      <Lock size={16} strokeWidth={1.75} />사진은 이 PC 밖으로 나가지 않아요
    </span>
  {/if}
  <span class="visually-hidden" role="status">
    {library.jobs ? announcement(library.jobs, library.folders) : ""}
  </span>
</footer>

<style>
  footer {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: 0 var(--sp-2) 0 var(--sp-6);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
    font-size: var(--fs-13);
    white-space: nowrap;
  }

  .open {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: var(--h-s);
    margin-left: calc(-1 * var(--sp-2));
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--r-s);
    background: none;
  }

  .open:hover {
    background: var(--surface-2);
  }

  .problem b,
  .problem > :global(svg) {
    color: var(--danger);
  }

  .bar {
    width: 160px;
  }

  .private {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-left: auto;
    padding-right: var(--sp-4);
    color: var(--text-3);
  }

  @media (max-width: 1159px) {
    .private {
      display: none;
    }

    footer > :global(.button) {
      margin-left: auto;
    }
  }
</style>
