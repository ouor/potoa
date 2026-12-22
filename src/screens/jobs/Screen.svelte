<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Clock from "@lucide/svelte/icons/clock";
  import FolderOutput from "@lucide/svelte/icons/folder-output";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import X from "@lucide/svelte/icons/x";
  import { CommandError, commands, type FaceStage, type Job, type ProblemFile } from "$lib/api";
  import { copies } from "$lib/app/copies.svelte";
  import { copyResult } from "$lib/app/copy-words";
  import DisconnectedFolders from "$lib/app/DisconnectedFolders.svelte";
  import EditQuestions from "$lib/app/EditQuestions.svelte";
  import { ERROR_WORDS } from "$lib/app/errors";
  import { bringButtons } from "$lib/app/controls.svelte";
  import { startFullRun } from "$lib/app/full-run";
  import { analyzedPhotos, isGrouping, jobWords, trialSize } from "$lib/app/job-words";
  import JobProblem from "$lib/app/JobProblem.svelte";
  import { isTyping } from "$lib/app/keys";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { count, dateText, leftText, momentText, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import { onMount } from "svelte";
  import Originals from "./Originals.svelte";
  import Skipped from "./Skipped.svelte";
  import { skippedText, stagesOf } from "./stages";

  /** What runs, what comes next and which files need a look (S11). */
  const overview = $derived(library.jobs);
  const job = $derived(overview?.jobs[0]);
  const words = $derived(overview && jobWords(overview, library.folders));
  const analyzed = $derived(overview && analyzedPhotos(overview, library.folders));
  const writes = $derived(job?.kind === "save" || job?.kind === "restore");
  const folders = $derived(library.folders ?? []);
  const cloudOnly = $derived(folders.reduce((sum, folder) => sum + folder.cloudOnly, 0));
  const skipped = $derived(skippedText(folders));
  const editQuestions = $derived(library.summary?.editQuestions ?? 0);

  let faces = $state<FaceStage | null>(null);
  let problems = $state.raw<ProblemFile[]>([]);
  /** Why these could not be read. */
  let unread = $state.raw<CommandError | null>(null);
  const kinds = $derived(overview?.jobs.map(({ kind }) => kind).join() ?? "");
  async function load(isCurrent = () => true) {
    const [files, people] = await Promise.all([commands.listProblemFiles(), commands.getPeople()]);
    if (!isCurrent()) return;
    unread = files.status === "error" ? new CommandError(files.error) : null;
    if (files.status === "ok") problems = files.data;
    if (people.status === "ok") faces = people.data.stage;
  }
  followLibrary(load, () => kinds);
  const stages = $derived(overview ? stagesOf(overview, faces) : []);

  /** Not the close button: its tooltip would take the first Escape. */
  let heading = $state<HTMLElement | null>(null);
  onMount(() => heading?.focus());
  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || navigation.viewer || isTyping(event))
      return;
    event.preventDefault();
    navigation.closeJobs();
  }

  // The job

  const kind = $derived(job?.kind);
  $effect(() => (kind ? bringButtons(kind) : undefined));

  let working = $state(false);
  async function run(action: () => Promise<unknown>) {
    working = true;
    await action();
    await library.loadJobs();
    working = false;
  }
  const analyzeNew = async () => {
    if ((await attempt(commands.startNewPhotos())) !== undefined) library.changed(true);
  };
  const pause = (id: number) => run(() => attempt(commands.pauseJob(id)));
  const resume = (id: number) => run(() => attempt(commands.resumeJob(id, "normal")));

  /** Its photos are all done, so their number says nothing any more. */
  const grouping = $derived(!!job && (isGrouping(job) || job.total === 0));

  function explain({ kind, status, position }: Job): string {
    if (status !== "running") return "";
    switch (kind) {
      case "import":
        return "읽은 사진부터 바로 볼 수 있어요";
      case "trial":
        return "시험이 끝나면 결과를 보고 모든 사진을 분석할 수 있어요";
      case "save":
      case "restore":
        return "한 파일씩 확인하며 바꿔요. 중간에 멈춰도 사진은 망가지지 않아요";
      case "copy":
        return "원본은 그대로 두고 복사만 해요. 끝난 복사본은 멈춰도 남아요";
      case "tags":
      case "faces": {
        const first = "최근 사진부터 분석해요. 끝난 사진은 바로 찾을 수 있어요";
        if (position?.type === "grouping")
          return "사진은 모두 봤어요. 다 모으면 인물에서 볼 수 있어요";
        if (kind === "faces") return "찾은 얼굴은 비슷한 것끼리 인물 화면에 모여요";
        if (!position) return first;
        if (position.type === "undated") return `${first}. 지금은 날짜 모르는 사진을 보고 있어요`;
        const month = position.month ? `-${String(position.month).padStart(2, "0")}` : "";
        return `${first}. 지금은 ${dateText(`${position.year}${month}`)} 사진을 보고 있어요`;
      }
    }
  }

  // Files

  async function retry(files: ProblemFile[]) {
    const paths = files.length === problems.length ? [] : files.map(({ path }) => path);
    if ((await attempt(commands.retryProblemFiles(paths))) === undefined) return;
    const byModel = files.every(({ code }) => code.startsWith("model"));
    say(byModel ? "다음에 분석할 때 다시 해 볼게요" : "파일을 다시 읽어 볼게요");
    await Promise.all([load(), library.loadJobs()]);
  }
  const originals = $derived(problems.filter(({ code }) => code === "originalLeft"));
  const others = $derived(problems.filter(({ code }) => code !== "originalLeft"));
  let editing = $state(false);
  const lastCopy = $derived(copies.runs.find((run) => !run.isOpen));
</script>

{#snippet files()}
  <section>
    <div class="line">
      <h2>문제가 있는 파일 {count(others.length)}개</h2>
      {#if others.length > 3}
        <span class="end">
          <Button size="s" onclick={() => retry(others)}>모두 다시 시도</Button>
        </span>
      {/if}
    </div>
    {#if others.length === 0}
      <p class="sub">
        {originals.length > 0 ? "나머지 파일은 모두 읽었어요" : "모든 파일을 읽었어요"}
      </p>
    {:else}
      <p class="sub">이 파일만 건너뛰고 나머지는 계속해요. 원본 파일은 그대로예요</p>
      <FileList
        files={others}
        title="문제가 있는 파일"
        first={3}
        reason={({ code }) => ERROR_WORDS[code].title}
      >
        {#snippet actions(problem)}
          <Button size="s" onclick={() => retry([problem])}>다시 시도</Button>
        {/snippet}
      </FileList>
    {/if}
  </section>
{/snippet}

<svelte:window onkeydown={keydown} />

<div class="page">
  <header>
    <h1 bind:this={heading} tabindex="-1">작업 현황</h1>
    <IconButton icon={X} label="닫기" shortcut="Esc" quiet onclick={() => navigation.closeJobs()} />
  </header>

  <section class="current">
    {#if job && words}
      {#if job.problem && !writes && job.kind !== "copy"}
        <JobProblem {job} problem={job.problem} />
      {/if}
      <div class="line">
        <b class="big">{words.look === "problem" ? "멈췄어요" : words.title}</b>
        {#if !grouping}
          <span>
            {typeof job.total === "number"
              ? `${count(job.done)} / ${count(job.total)}${writes ? "개" : "장"}`
              : `${photoCount(job.done)} 찾음`}
          </span>
        {/if}
        {#if job.status === "running" && typeof job.secondsLeft === "number"}
          <span class="sub">{leftText(job.secondsLeft)}</span>
        {/if}
        <span class="end">
          {#if writes}
            <Button onclick={() => navigation.open("save")}>자세히 보기</Button>
          {:else if job.kind === "copy"}
            <Button onclick={() => copies.showJob(job.id)}>
              {job.problem ? "해결 방법 보기" : "자세히 보기"}
            </Button>
          {:else if words.action === "pause"}
            <Button icon={Pause} disabled={working} onclick={() => pause(job.id)}>일시정지</Button>
          {:else if words.action === "resume"}
            <Button variant="primary" icon={Play} disabled={working} onclick={() => resume(job.id)}>
              이어서 하기
            </Button>
          {/if}
        </span>
      </div>
      {#if typeof job.total === "number" && !grouping}
        <ProgressBar value={job.done} max={job.total} label={words.title} />
      {/if}
      {#if explain(job)}<p class="sub">{explain(job)}</p>{/if}
      {#if job.skipped > 0}
        <p class="sub">
          {photoCount(job.skipped)}은 파일을 열지 못해 건너뛰었어요. 끝난 뒤에 다시 해 볼 수 있어요
        </p>
      {/if}
    {:else if overview}
      <div class="line">
        {#if overview.idle === "noFolder"}
          <b class="big">아직 불러온 사진이 없어요</b>
          <span class="end">
            <Button variant="primary" onclick={() => navigation.open("photos")}>
              사진 화면으로
            </Button>
          </span>
        {:else if overview.idle === "imported"}
          <b class="big">사진 {photoCount(overview.photos)}을 읽었어요</b>
          <span class="end">
            <Button variant="primary" onclick={() => setup.resume()}>
              {photoCount(trialSize(overview.photos))} 먼저 해 보기
            </Button>
          </span>
        {:else if overview.idle === "trialDone"}
          <div>
            <b class="big">시험이 끝났어요</b>
            <p class="sub">아직 분석하지 않은 사진이 있어요. 분석하는 동안에도 앱을 쓸 수 있어요</p>
          </div>
          <span class="end">
            <Button variant="primary" disabled={working} onclick={() => run(startFullRun)}>
              남은 사진 분석하기
            </Button>
          </span>
        {:else if overview.idle === "photosLeft"}
          <div>
            <b class="big">아직 분석하지 않은 사진 {photoCount(overview.left)}이 있어요</b>
            <p class="sub">새로 찾았거나 지난번에 건너뛴 사진이에요</p>
          </div>
          <span class="end">
            <Button variant="primary" disabled={working} onclick={() => run(analyzeNew)}>
              남은 사진 분석하기
            </Button>
          </span>
        {:else}
          <b class="big finished">
            <Check size={20} strokeWidth={2.25} />{analyzed ? photoCount(analyzed) : "사진"} 분석이 끝났어요
          </b>
        {/if}
      </div>
    {:else if library.jobsError}
      <LoadProblem title="작업 현황을 불러오지 못했어요" error={library.jobsError} />
    {/if}
  </section>

  <div class="columns">
    <div class="files">
      {#if editQuestions > 0}
        <Notice title="편집한 것 같은 사진 {photoCount(editQuestions)}이 있어요">
          {#snippet actions()}
            <Button size="s" onclick={() => (editing = true)}>확인하기</Button>
          {/snippet}
        </Notice>
      {/if}
      {#if lastCopy}
        <Notice
          icon={FolderOutput}
          title="{copyResult(lastCopy).title}{lastCopy.failed.length > 0
            ? `. ${photoCount(lastCopy.failed.length)}은 복사하지 못했어요`
            : ''}"
          text="{momentText(lastCopy.startedAt)}, {lastCopy.folder.split('\\').at(-1)} 폴더"
        >
          {#snippet actions()}
            <Button size="s" onclick={() => (copies.shown = { run: lastCopy.id })}>
              결과 보기
            </Button>
          {/snippet}
        </Notice>
      {/if}
      <DisconnectedFolders />
      <Skipped />
      <Originals files={originals} />
      {#if cloudOnly > 0}
        <Notice
          title="OneDrive에만 있는 사진 {photoCount(cloudOnly)}은 읽지 않았어요"
          text="탐색기에서 ‘항상 이 장치에 유지’를 고른 뒤 폴더를 다시 확인하세요"
        >
          {#snippet actions()}
            <Button size="s" onclick={() => run(() => attempt(commands.rescan()))}>
              다시 확인
            </Button>
          {/snippet}
        </Notice>
      {/if}
      {#if unread}
        <LoadProblem
          title="문제가 있는 파일을 불러오지 못했어요"
          error={unread}
          onretry={() => load()}
        />
      {:else}
        {@render files()}
      {/if}
    </div>

    <section>
      <h2>순서</h2>
      <ol>
        {#each stages as stage (stage.name)}
          <li class={stage.is}>
            {#if stage.is === "done"}
              <Check size={18} strokeWidth={2.25} />
            {:else if stage.is === "now"}
              <ChevronRight size={18} strokeWidth={2.25} />
            {:else if stage.is === "unknown"}
              <span class="blank"></span>
            {:else}
              <Clock size={18} strokeWidth={1.75} />
            {/if}
            <span>{stage.name}</span>
            <span class="meta">{stage.note}</span>
          </li>
        {/each}
      </ol>
      {#if skipped}<p class="meta">건너뛴 파일: {skipped}</p>{/if}
    </section>
  </div>
</div>

<EditQuestions open={editing} onclose={() => (editing = false)} />

<style>
  .page {
    padding: var(--sp-6) var(--page-x);
  }

  header,
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }

  header {
    justify-content: space-between;
    padding-bottom: var(--sp-4);
  }

  h2 {
    font-size: var(--fs-16);
    line-height: var(--lh-16);
  }

  .end {
    margin-left: auto;
  }

  .big {
    font-size: var(--fs-20);
    line-height: var(--lh-20);
  }

  .finished {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .finished :global(svg),
  li.done :global(svg) {
    color: var(--accent);
  }

  .current {
    display: grid;
    gap: var(--sp-3);
    padding-bottom: var(--sp-8);
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: var(--sp-10);
  }

  .files {
    display: grid;
    align-content: start;
    gap: var(--sp-3);
  }

  .files .line {
    min-height: var(--h-s);
  }

  ol {
    padding: var(--sp-1) 0 var(--sp-3);
  }

  li {
    display: grid;
    grid-template-columns: 24px 1fr auto;
    align-items: center;
    gap: var(--sp-2);
    min-height: 44px;
  }

  li.now {
    font-weight: var(--fw-strong);
  }

  .blank {
    width: 18px;
  }

  li.later {
    color: var(--text-2);
  }

  @media (max-width: 1159px) {
    .columns {
      grid-template-columns: minmax(0, 1fr) 260px;
      gap: var(--sp-6);
    }
  }
</style>
