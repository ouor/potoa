<script lang="ts">
  import Dialog from "$lib/ui/Dialog.svelte";
  import { copies } from "../copies.svelte";
  import { copyResult } from "../copy-words";
  import Form from "./Form.svelte";
  import Progress from "./Progress.svelte";
  import Result from "./Result.svelte";

  /** Copying from the first question to the result, in one place (PRD OUT). */
  const { target, run, job } = $derived(copies);
  const stopped = $derived(job?.status === "paused" || job?.status === "interrupted");
  const title = $derived.by(() => {
    if (!run) return "폴더로 복사";
    if (!run.isOpen) return copyResult(run).title;
    return stopped ? "복사를 멈췄어요" : "폴더로 복사하는 중";
  });
</script>

<Dialog
  open={target !== null || run !== undefined}
  onclose={() => (copies.shown = null)}
  {title}
  wide={run !== undefined && !run.isOpen && run.failed.length > 0}
>
  {#if target}
    {#key target}<Form {target} />{/key}
  {:else if run?.isOpen}
    <Progress {run} {job} />
  {:else if run}
    <Result {run} />
  {/if}
</Dialog>
