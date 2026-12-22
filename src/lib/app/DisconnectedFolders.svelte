<script lang="ts">
  import FolderX from "@lucide/svelte/icons/folder-x";
  import { commands } from "$lib/api";
  import { josa } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { attempt, library } from "./library.svelte";

  /** One line for each folder on a drive that is not there. */
  const folders = $derived(library.folders?.filter((folder) => !folder.connected) ?? []);

  async function check() {
    if ((await attempt(commands.rescan())) !== undefined) await library.loadJobs();
  }
</script>

{#each folders as folder (folder.id)}
  <Notice
    icon={FolderX}
    title="{josa(folder.path, '이/가')} 연결되지 않았어요"
    text="작은 그림으로 계속 볼 수 있어요"
  >
    {#snippet actions()}<Button size="s" onclick={check}>다시 확인</Button>{/snippet}
  </Notice>
{/each}
