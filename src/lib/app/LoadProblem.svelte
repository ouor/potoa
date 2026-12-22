<script lang="ts">
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { errorWords } from "./errors";
  import { library } from "./library.svelte";

  /**
   * In place of what most screens need of the library, when it could not be read. Without
   * `error` it is about the summary, the folders and the tags.
   */
  type Props = { title: string; error?: unknown; onretry?: () => Promise<unknown> };
  let { title, error = library.error, onretry = () => library.retry() }: Props = $props();

  let busy = $state(false);
  async function retry() {
    busy = true;
    await onretry();
    busy = false;
  }
</script>

<Notice tone="danger" {title} text={errorWords(error).help}>
  {#snippet actions()}
    <Button size="s" busy={busy && "불러오는 중"} onclick={retry}>다시 시도</Button>
  {/snippet}
</Notice>
