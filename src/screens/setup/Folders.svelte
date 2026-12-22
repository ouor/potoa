<script lang="ts">
  import Folder from "@lucide/svelte/icons/folder";
  import FolderX from "@lucide/svelte/icons/folder-x";
  import Lock from "@lucide/svelte/icons/lock";
  import Plus from "@lucide/svelte/icons/plus";
  import { commands, type DateSource, type FolderId, type ProblemFile } from "$lib/api";
  import { ERROR_WORDS } from "$lib/app/errors";
  import { addFolder, unreadableText, UNREADABLE_HELP } from "$lib/app/folders";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { setup, showUndated } from "$lib/app/setup.svelte";
  import { count, photoCount, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Path from "$lib/ui/Path.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";

  /** Step 1: `folder` while choosing and reading, `read` with what was found (IMP-13). */
  const folders = $derived(library.folders ?? []);
  const summary = $derived(library.summary);
  const reading = $derived(library.jobs?.jobs.find((job) => job.kind === "import"));

  /** Back at the list of folders after everything was read. */
  let changing = $state(false);
  const isRead = $derived(
    !reading && !changing && folders.length > 0 && !!summary && summary.photos > 0,
  );

  let choosing = $state(false);
  async function choose() {
    choosing = true;
    if (await addFolder()) changing = false;
    choosing = false;
  }
  async function remove(folder: FolderId) {
    if ((await attempt(commands.removeFolder(folder))) !== undefined) library.changed(true);
  }

  const unreadable = $derived(unreadableText(folders));
  async function checkAgain() {
    if ((await attempt(commands.rescan())) !== undefined) await library.loadJobs();
  }

  // Files that are not photos

  const VIDEOS = ["mp4", "mov", "avi", "mkv", "wmv", "m4v", "3gp", "webm", "mts"];
  const skipped = $derived.by(() => {
    const files = new Map<string, number>();
    for (const each of folders.flatMap((folder) => folder.skipped)) {
      const name = each.extension.toLowerCase();
      files.set(name, (files.get(name) ?? 0) + each.files);
    }
    return [...files].sort(([, a], [, b]) => b - a);
  });
  const skippedText = $derived.by(() => {
    const sum = (list: [string, number][]) => list.reduce((total, [, files]) => total + files, 0);
    const videos = sum(skipped.filter(([name]) => VIDEOS.includes(name)));
    const others = sum(skipped) - videos;
    const parts = [
      videos > 0 ? `동영상 ${count(videos)}개` : "",
      others > 0 ? `그 밖의 파일 ${count(others)}개` : "",
    ].filter(Boolean);
    return parts.length > 0 ? `${parts.join("와 ")}는 건너뛰었어요` : null;
  });
  /** Files that could not be read, or not all of them. */
  let problems = $state.raw<ProblemFile[]>([]);
  followLibrary(async (isCurrent) => {
    const answer = await commands.listProblemFiles();
    if (isCurrent() && answer.status === "ok") problems = answer.data;
  });

  const extensions = (files: [string, number][]) =>
    files.map(([name, files]) => `${name.toUpperCase()} ${count(files)}개`).join(", ");
  let details = $state(false);

  const cloudOnly = $derived(folders.reduce((sum, folder) => sum + folder.cloudOnly, 0));

  const EXPLAINED: Record<DateSource, string> = {
    human: "직접 고른 날짜",
    capture: "사진 정보에 적힘",
    fileName: "카카오톡, 휴대폰 사진",
    post: "X에서 받은 사진",
  };
</script>

{#snippet unreadableNotice()}
  {#if unreadable}
    <Notice tone="unsure" title={unreadable} text={UNREADABLE_HELP}>
      {#snippet actions()}
        <Button size="s" onclick={checkAgain}>다시 확인</Button>
      {/snippet}
    </Notice>
  {/if}
{/snippet}

{#snippet skippedLine()}
  {#if skippedText}
    <p class="meta">
      {skippedText}
      <LinkButton aria-expanded={details} onclick={() => (details = !details)}>
        {details ? "접기" : "자세히"}
      </LinkButton>
      {#if details}<br />{extensions(skipped)}. 이 파일들은 그대로 있어요{/if}
    </p>
  {/if}
{/snippet}

{#if isRead && summary}
  <header>
    <h1>사진 {photoCount(summary.photos)}을 읽었어요</h1>
    <p>
      {summary.undated > 0
        ? "날짜와 위치가 적혀 있지 않은 사진도 사람과 태그로 똑같이 찾을 수 있어요"
        : "이제 사람, 태그, 날짜로 찾을 수 있게 정리할게요"}
    </p>
  </header>
  <table>
    <thead><tr><th>날짜를 알아낸 곳</th><th>사진</th></tr></thead>
    <tbody>
      {#each summary.dates.filter((source) => source.photos > 0) as { source, photos } (source)}
        <tr>
          <td>{SOURCE_NAMES[source]} <span class="meta">{EXPLAINED[source]}</span></td>
          <td>{photoCount(photos)}</td>
        </tr>
      {/each}
      {#if summary.undated > 0}
        <tr>
          <td>날짜 모름 <span class="meta">폴더별로 모아 보여드려요</span></td>
          <td>{photoCount(summary.undated)}</td>
        </tr>
      {/if}
    </tbody>
  </table>
  {@render unreadableNotice()}
  <div class="small">
    <p class="meta">위치가 있는 사진 {photoCount(summary.withPlace)}</p>
    {@render skippedLine()}
    {#if problems.length > 0}
      <p class="meta">
        문제가 있어 건너뛴 파일 {count(problems.length)}개
        <FileList
          files={problems}
          title="문제가 있는 파일"
          first={0}
          reason={({ code }) => ERROR_WORDS[code].title}
        />
      </p>
    {/if}
    <p class="meta">
      폴더 {count(folders.length)}개에서 읽었어요
      <LinkButton onclick={() => (changing = true)}>폴더 추가하거나 빼기</LinkButton>
    </p>
  </div>
  <div>
    <div class="buttons">
      <Button variant="primary" size="l" onclick={() => setup.go("models")}>다음</Button>
      {#if summary.undated > 0}
        <Button size="l" onclick={showUndated}>날짜 정하러 가기</Button>
      {/if}
    </div>
    {#if summary.undated > 0}<p class="meta later">
        날짜는 나중에 언제든 정할 수 있어요. 앱 안에서만 바뀌고 사진 파일은 그대로예요
      </p>{/if}
  </div>
{:else}
  <header>
    <p>사람, 장소, 음식, 연도로 내 사진을 찾아 주는 앱이에요</p>
    <h1>사진이 어느 폴더에 있나요?</h1>
    <p>폴더 안의 폴더까지 모두 읽어요. 사진 파일은 ‘파일에 태그 쓰기’를 직접 누를 때만 바뀌어요</p>
  </header>
  {#if library.error && !library.folders}
    <LoadProblem title="사진 폴더를 불러오지 못했어요" />
  {:else if folders.length === 0}
    <div>
      <Button variant="primary" size="l" icon={Folder} onclick={choose} disabled={choosing}>
        폴더 고르기
      </Button>
    </div>
  {:else}
    <ul>
      {#each folders as folder (folder.id)}
        {const files = $derived(
          folder.skipped.map(({ extension, files }): [string, number] => [extension, files]),
        )}
        <li>
          {#if folder.connected}
            <Folder size={18} strokeWidth={1.75} />
          {:else}
            <FolderX size={18} strokeWidth={1.75} />
          {/if}
          <div class="folder">
            <b><Path path={folder.path} /></b>
            {#if !folder.connected}
              <span class="meta">연결되지 않았어요. 드라이브를 연결하면 이어서 읽어요</span>
            {:else if reading}
              <span class="meta">
                {folder.photos > 0 ? `사진 ${photoCount(folder.photos)}, ` : ""}읽는 중
              </span>
            {:else if folder.photos === 0}
              <span class="meta">
                볼 수 있는 사진이 없어요{files.length > 0
                  ? `. ${extensions(files)}를 찾았어요`
                  : ""}
              </span>
            {:else}
              <span class="meta">사진 {photoCount(folder.photos)}</span>
            {/if}
          </div>
          <Button
            size="s"
            variant="ghost"
            aria-label="{folder.path} 빼기"
            onclick={() => remove(folder.id)}
          >
            빼기
          </Button>
        </li>
      {/each}
    </ul>
    <div>
      <Button icon={Plus} onclick={choose} disabled={choosing}>
        {!reading && summary?.photos === 0 ? "다른 폴더 고르기" : "폴더 추가"}
      </Button>
    </div>
  {/if}
  {#if !reading}{@render unreadableNotice()}{/if}
  {#if cloudOnly > 0}
    <Notice
      title="OneDrive에만 있는 사진 {photoCount(cloudOnly)}은 읽지 않았어요"
      text="탐색기에서 ‘항상 이 장치에 유지’를 고른 뒤 폴더를 다시 확인하세요"
    >
      {#snippet actions()}
        <Button size="s" onclick={checkAgain}>다시 확인</Button>
      {/snippet}
    </Notice>
  {/if}
  <div class="note">
    <Lock size={18} strokeWidth={1.75} />
    <b>사진은 이 PC 밖으로 나가지 않아요</b>
  </div>
  {#if folders.length > 0}
    {@render skippedLine()}
    <div class="buttons">
      {#if changing && !reading && summary && summary.photos > 0}
        <Button variant="primary" size="l" onclick={() => (changing = false)}>
          읽은 사진 확인하기
        </Button>
      {:else}
        <Button
          variant="primary"
          size="l"
          disabled={!reading && !summary?.photos}
          onclick={() => setup.go("models")}
        >
          다음
        </Button>
      {/if}
      {#if reading}
        <span class="sub wait" role="status">
          {reading.done > 0 ? `${photoCount(reading.done)} 찾음. ` : ""}읽는 동안 다음으로 가도 돼요
        </span>
      {/if}
    </div>
  {/if}
{/if}

<style>
  table {
    max-width: 520px;
  }

  .small {
    display: grid;
    gap: var(--sp-1);
  }

  .later {
    margin-top: var(--sp-3);
  }

  ul {
    border-top: 1px solid var(--line);
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 60px;
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--line);
  }

  li > :global(svg) {
    flex: none;
    color: var(--text-2);
  }

  .folder {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .wait {
    align-self: center;
  }
</style>
