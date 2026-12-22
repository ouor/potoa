<script lang="ts">
  import { commands, type ProblemFile } from "$lib/api";
  import { attempt } from "$lib/app/library.svelte";
  import { count } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import Notice from "$lib/ui/Notice.svelte";

  /**
   * Originals that a save which never ended left under another name. Above all the user
   * must not delete them.
   */
  let { files }: { files: ProblemFile[] } = $props();
</script>

{#if files.length > 0}
  <Notice
    tone="unsure"
    title="다른 이름으로 남은 원본 사진 {count(files.length)}개를 지우지 마세요"
    text="파일에 태그를 쓰다가 끊겨 원본이 ‘.potoa-’로 시작하는 이름으로 남았어요. 같은 폴더의 사진과 비교해 보고, ‘바다 원본.jpg’처럼 이름을 바꾸면 다시 사진으로 읽어요"
  >
    {#snippet actions()}
      <FileList {files} title="다른 이름으로 남은 원본" first={0}>
        {#snippet actions(file)}
          {#if typeof file.file !== "number"}
            <Button size="s" onclick={() => attempt(commands.showProblemFile(file.path))}>
              폴더에서 보기
            </Button>
          {/if}
        {/snippet}
      </FileList>
    {/snippet}
  </Notice>
{/if}
