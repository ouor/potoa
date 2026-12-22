<script lang="ts">
  import Lock from "@lucide/svelte/icons/lock";
  import { commands, type Backup } from "$lib/api";
  import { attempt, library } from "$lib/app/library.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { showUndated } from "$lib/app/setup.svelte";
  import { APP_NAME } from "$lib/app/name";
  import { momentText, photoCount, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Segmented from "$lib/ui/Segmented.svelte";
  import type { Snippet } from "svelte";
  import Faces from "./Faces.svelte";
  import Folders from "./Folders.svelte";
  import Licenses from "./Licenses.svelte";
  import Programs from "./Programs.svelte";

  /** Everything on one page; a change applies at once (S12). */
  const summary = $derived(library.summary);

  let backups = $state.raw<Backup[] | null>(null);
  /** They could not be read. */
  let noBackups = $state(false);
  async function loadBackups() {
    const answer = await commands.listBackups();
    noBackups = answer.status === "error";
    if (answer.status === "ok") backups = answer.data;
  }
  void loadBackups();

  let version = $state("");
  void commands.getAppVersion().then((text) => (version = text));
  let showsLicenses = $state(false);
</script>

{#snippet part(title: string, content: Snippet)}
  <section>
    <h2>{title}</h2>
    <div>{@render content()}</div>
  </section>
{/snippet}

{#snippet folders()}<Folders />{/snippet}
{#snippet dates()}
  {#if summary}
    <dl>
      {#each summary.dates as { source, photos } (source)}
        <div>
          <dt>{SOURCE_NAMES[source]}</dt>
          <dd>{photoCount(photos)}</dd>
        </div>
      {/each}
      <div>
        <dt>날짜 모름</dt>
        <dd>{photoCount(summary.undated)}</dd>
      </div>
      <div>
        <dt>위치 있음</dt>
        <dd>{photoCount(summary.withPlace)}</dd>
      </div>
    </dl>
    {#if summary.undated > 0}<Button size="s" onclick={showUndated}>날짜 정하러 가기</Button>{/if}
  {/if}
{/snippet}
{#snippet look()}
  <Segmented
    label="화면 밝기"
    options={[
      { value: "system", label: "Windows 설정 따르기" },
      { value: "light", label: "밝게" },
      { value: "dark", label: "어둡게" },
    ]}
    value={settings.current?.theme ?? "system"}
    onchange={(theme) => settings.change({ theme })}
  />
{/snippet}
{#snippet programs()}<Programs />{/snippet}
{#snippet faces()}<Faces ondeleted={loadBackups} />{/snippet}
{#snippet privacy()}
  <p class="private">
    <Lock size={18} strokeWidth={1.75} /><b>포토아는 사진을 이 PC 밖으로 보내지 않아요</b>
  </p>
  <p class="sub">
    이와 별개로, 앱 창을 그리는 Windows 구성요소(WebView2)가 Microsoft에 연결할 수 있어요. 포토아가
    사진을 보내려고 여는 연결은 아니에요
  </p>
{/snippet}
{#snippet backup()}
  <p>앱이 기억하는 태그, 이름, 날짜를 하루에 한 번, 최근 3개까지 자동으로 보관해요</p>
  <p class="sub">
    {#if noBackups}
      백업을 불러오지 못했어요. <LinkButton onclick={loadBackups}>다시 시도</LinkButton>
    {:else if backups?.[0]}
      마지막 백업 {momentText(backups[0].madeAt)}
    {:else if backups}
      아직 백업이 없어요. 다음에 앱을 켤 때 만들어요
    {/if}
  </p>
{/snippet}
{#snippet about()}
  <div class="line">
    <Button onclick={() => (showsLicenses = true)}>라이선스 보기</Button>
    <Button onclick={() => attempt(commands.openLogFolder())}>기록 폴더 열기</Button>
    <span class="meta">{APP_NAME} {version}</span>
  </div>
{/snippet}

<div class="page">
  <h1>설정</h1>
  {@render part("사진 폴더", folders)}
  {@render part("날짜와 위치", dates)}
  {@render part("화면", look)}
  {@render part("사진을 알아보는 AI", programs)}
  {@render part("얼굴 정보", faces)}
  {@render part("개인정보", privacy)}
  {@render part("백업", backup)}
  {@render part("정보", about)}
</div>

<Licenses open={showsLicenses} onclose={() => (showsLicenses = false)} />

<style>
  .page {
    max-width: calc(960px + 2 * var(--page-x));
    padding: var(--sp-6) var(--page-x);
  }

  section {
    display: grid;
    grid-template-columns: 180px minmax(0, 1fr);
    gap: var(--sp-8);
    padding: var(--sp-6) 0;
  }

  section + section {
    border-top: 1px solid var(--line);
  }

  h2 {
    font-size: var(--fs-16);
    line-height: var(--lh-16);
  }

  dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-6);
    padding-bottom: var(--sp-3);
  }

  dl > div {
    display: flex;
    gap: var(--sp-2);
  }

  dt {
    color: var(--text-2);
  }

  .private,
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .line {
    gap: var(--sp-3);
  }

  .page :global(.list > li) {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) 0;
    border-bottom: 1px solid var(--line);
  }

  .page :global(.list > li:first-child) {
    padding-top: 0;
  }

  .page :global(.list > li:last-child) {
    padding-bottom: 0;
    border-bottom: 0;
  }

  .page :global(.list > li > svg) {
    flex: none;
    color: var(--text-2);
  }

  .page :global(.list .grow) {
    flex: 1;
    min-width: 0;
  }

  .page :global(.unsure) {
    color: var(--unsure);
  }

  @media (max-width: 1159px) {
    section {
      grid-template-columns: 130px minmax(0, 1fr);
      gap: var(--sp-6);
    }
  }
</style>
