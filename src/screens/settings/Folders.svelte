<script lang="ts">
  import Folder from "@lucide/svelte/icons/folder";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import Plus from "@lucide/svelte/icons/plus";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { commands, type Folder as PhotoFolder } from "$lib/api";
  import { addFolder, unreadableText, UNREADABLE_HELP } from "$lib/app/folders";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { attempt, library } from "$lib/app/library.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Path from "$lib/ui/Path.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";

  let removing = $state.raw<PhotoFolder | null>(null);
  let choosing = $state(false);

  async function add() {
    choosing = true;
    if (await addFolder()) say("폴더를 추가했어요. 사진을 읽고 있어요");
    choosing = false;
  }

  async function check() {
    if ((await attempt(commands.rescan())) === undefined) return;
    await library.loadJobs();
    say("바뀐 사진이 있는지 다시 확인해요");
  }

  async function remove() {
    const folder = removing;
    removing = null;
    if (!folder || (await attempt(commands.removeFolder(folder.id))) === undefined) return;
    library.changed(true);
    say("목록에서 뺐어요. 사진 파일은 그대로예요");
  }
</script>

{#if library.error && !library.folders}
  <div class="problem"><LoadProblem title="사진 폴더를 불러오지 못했어요" /></div>
{/if}
<ul class="list">
  {#each library.folders ?? [] as folder (folder.id)}
    <li>
      {#if folder.connected}
        <Folder size={18} strokeWidth={1.75} />
      {:else}
        <HardDrive size={18} strokeWidth={1.75} />
      {/if}
      <div class="grow">
        <b><Path path={folder.path} /></b>
        {#if folder.connected}
          <p class="meta">사진 {photoCount(folder.photos)}</p>
        {:else}
          <p class="meta unsure">
            드라이브가 연결되지 않았어요. 사진 {photoCount(folder.photos)}은 작은 그림으로 계속 볼
            수 있어요
          </p>
        {/if}
        {#if folder.connected && folder.missing > 0}
          <p class="meta unsure">
            찾을 수 없는 사진 {photoCount(folder.missing)}. 옮겼다면 옮긴 폴더를 추가하세요. 태그는
            남아 있어요
          </p>
        {/if}
        {#if unreadableText([folder])}
          <p class="meta unsure">{unreadableText([folder])}. {UNREADABLE_HELP}</p>
        {/if}
        {#if folder.cloudOnly > 0}
          <p class="meta unsure">
            OneDrive에만 있는 사진 {photoCount(folder.cloudOnly)}은 읽지 않았어요. 탐색기에서 ‘항상
            이 장치에 유지’를 고른 뒤 다시 확인하세요
          </p>
        {/if}
      </div>
      <Button size="s" variant="ghost" onclick={() => (removing = folder)}>목록에서 빼기</Button>
    </li>
  {/each}
  <li class="buttons">
    <Button icon={Plus} disabled={choosing} onclick={add}>폴더 추가</Button>
    {#if library.folders?.length}
      <Button icon={RefreshCw} onclick={check}>다시 확인</Button>
      <span class="meta">목록에서 빼도 사진 파일은 그대로예요</span>
    {/if}
  </li>
</ul>

<ConfirmDialog
  open={removing !== null}
  oncancel={() => (removing = null)}
  onconfirm={remove}
  title="목록에서 뺄까요?"
  text="{removing?.path ??
    ''}의 사진이 앱에서 보이지 않게 돼요. 사진 파일은 그대로예요. 다시 추가하면 태그도 돌아와요"
  confirm="목록에서 빼기"
/>

<style>
  .problem {
    margin-bottom: var(--sp-3);
  }

  .buttons {
    flex-wrap: wrap;
  }
</style>
