<script lang="ts">
  import { commands, onAppEvent, type Backup, type InterruptedChoice, type JobId } from "$lib/api";
  import { count, leftText, momentText, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import { onMount } from "svelte";
  import { isGrouping } from "./job-words";
  import { attempt, library } from "./library.svelte";
  import { navigation } from "./navigation.svelte";
  import { failedFiles, notReached } from "./save-words";
  import { saves } from "./saves.svelte";
  import { settings } from "./settings.svelte";
  import { setup } from "./setup.svelte";

  /**
   * What the app asks by itself, one at a time and the most urgent first: a damaged
   * database, closing during a job, a save and then a job the app did not finish.
   */
  let working = $state(false);
  async function run(action: () => Promise<unknown>) {
    working = true;
    await action();
    working = false;
  }
  /** These need an answer: Esc leaves them open. */
  const stay = () => undefined;

  // Damaged

  let backup = $state.raw<Backup | null | undefined>(undefined);
  $effect(() => {
    if (!settings.damaged) return;
    void commands.listBackups().then((all) => {
      backup = all.status === "ok" ? (all.data[0] ?? null) : null;
    });
  });

  // Closing

  let closing = $state(false);
  onMount(() =>
    onAppEvent((event) => {
      if (event.type === "closeRequested") closing = true;
    }),
  );
  const job = $derived(library.jobs?.jobs[0]);
  const writes = $derived(job?.kind === "save" || job?.kind === "restore");
  const copying = $derived(job?.kind === "copy");
  const progress = $derived.by(() => {
    if (!job) return "";
    if (isGrouping(job)) return "비슷한 얼굴을 모으고 있어요. ";
    if (job.total === 0) return "";
    const unit = writes ? "개" : "장";
    if (typeof job.total !== "number") return `${count(job.done)}${unit}까지 찾았어요. `;
    return `${count(job.done)} / ${count(job.total)}${unit}까지 끝났어요. `;
  });

  // An unfinished save

  const unfinished = $derived(saves.interrupted);
  /** Files already put back, or still to put back: it was taking a save back. */
  const restoring = $derived(
    unfinished !== null && (unfinished.restoreWaiting > 0 || unfinished.restored > 0),
  );
  const left = $derived(
    unfinished ? (restoring ? unfinished.restoreWaiting : notReached(unfinished)) : 0,
  );

  async function resolve(choice: InterruptedChoice) {
    if (!unfinished) return;
    const { id } = unfinished;
    const kind = restoring || choice === "restore" ? "restore" : "save";
    if (choice === "leave") {
      await attempt(commands.resolveInterruptedSave(id, choice));
      await saves.load();
      return;
    }
    const error = await saves.begin(kind, id, commands.resolveInterruptedSave(id, choice));
    if (error) return void saves.load();
    navigation.open("save");
  }

  // Unfinished analyses

  /** Answered already. */
  let answered = $state.raw<JobId[]>([]);
  const interrupted = $derived(
    library.jobs?.jobs.filter(
      ({ id, kind, status }) =>
        status === "interrupted" && kind !== "save" && kind !== "restore" && !answered.includes(id),
    ) ?? [],
  );
  const first = $derived(interrupted[0]);
  /** A copy is a question of its own; the rest go on together. */
  const together = $derived(
    interrupted.filter(({ kind }) => (kind === "copy") === (first?.kind === "copy")),
  );
  const TITLES = {
    import: "사진을 이어서 읽을까요?",
    trial: "이어서 시험할까요?",
    tags: "이어서 분석할까요?",
    faces: "이어서 얼굴을 찾을까요?",
    copy: "폴더로 복사하던 사진을 이어서 복사할까요?",
  };

  const later = () => (answered = [...answered, ...together.map(({ id }) => id)]);

  async function goOn() {
    const jobs = together;
    later();
    for (const { id } of jobs) await attempt(commands.resumeJob(id, "normal"));
    await library.loadJobs();
  }

  const shown = $derived.by(() => {
    if (settings.damaged) return "damaged";
    if (settings.error) return "settings";
    if (closing) return "closing";
    if (unfinished) return "save";
    if (first && !setup.open) return "job";
    return null;
  });

  /** Enter must not end the app, or change files. */
  let stayOpen = $state<HTMLElement | null>(null);
  let leave = $state<HTMLElement | null>(null);
  let again = $state<HTMLElement | null>(null);

  // Settings that cannot be read

  async function readSettings() {
    await settings.load();
    if (settings.current) setup.begin();
  }
</script>

<Dialog open={shown === "damaged"} onclose={stay} title="앱 정보가 손상됐어요">
  <p>
    사진은 그대로예요.
    {#if backup}
      {momentText(backup.madeAt)} 백업으로 되돌릴 수 있어요. 그 뒤에 바꾼 태그와 이름은 다시 정해야 해요
    {:else if backup === null}
      되돌릴 백업이 없어서, 빈 사진첩으로 새로 시작해야 해요
    {/if}
  </p>
  {#if backup === null}
    <ul>
      <li>폴더 목록, 직접 정한 태그와 날짜, 사람 이름, 만든 태그가 없어져요</li>
      <li>사진 분석을 처음부터 다시 해야 해요</li>
      <li>사진 파일에 써 둔 태그는 남지만, 쓰기 전으로 되돌릴 수는 없어요</li>
      <li>손상된 앱 정보는 지우지 않고 따로 보관해요</li>
    </ul>
  {/if}
  {#snippet actions()}
    <Button disabled={working} onclick={() => run(() => attempt(commands.quit()))}>종료</Button>
    {#if backup}
      <Button
        variant="primary"
        busy={working && "되돌리는 중"}
        onclick={() => run(() => attempt(commands.restoreBackup()))}
      >
        백업으로 되돌리기
      </Button>
    {:else if backup === null}
      <Button
        variant="primary"
        busy={working && "준비하는 중"}
        onclick={() => run(() => attempt(commands.startNewLibrary()))}
      >
        새로 시작하기
      </Button>
    {/if}
  {/snippet}
</Dialog>

<Dialog
  open={shown === "settings"}
  onclose={stay}
  focus={() => again}
  title="설정을 불러오지 못했어요"
>
  <p>사진은 그대로예요. 다시 시도해도 안 되면 앱을 껐다 켜 보세요</p>
  {#snippet actions()}
    <Button disabled={working} onclick={() => run(() => attempt(commands.quit()))}>종료</Button>
    <Button
      variant="primary"
      bind:ref={again}
      busy={working && "불러오는 중"}
      onclick={() => run(readSettings)}
    >
      다시 시도
    </Button>
  {/snippet}
</Dialog>

<Dialog
  open={shown === "closing"}
  onclose={() => working || (closing = false)}
  focus={() => stayOpen}
  title={!job
    ? "하던 일이 끝났어요"
    : writes
      ? "아직 사진 파일을 바꾸고 있어요"
      : copying
        ? "아직 사진을 복사하고 있어요"
        : "아직 분석하고 있어요"}
>
  <p>
    {progress}{!job
      ? "이제 종료해도 돼요"
      : writes
        ? "하던 파일만 마치고 종료해요. 모든 사진은 온전하고, 다음에 이어서 할 수 있어요"
        : copying
          ? "종료해도 끝난 복사본은 남고, 다음에 이어서 할 수 있어요"
          : "종료해도 다음에 이어서 할 수 있어요"}
  </p>
  {#snippet actions()}
    <Button busy={working && "마무리하는 중"} onclick={() => run(() => attempt(commands.quit()))}>
      {job ? "멈추고 종료" : "종료"}
    </Button>
    <Button
      variant="primary"
      bind:ref={stayOpen}
      disabled={working}
      onclick={() => (closing = false)}
    >
      {job ? "계속 작업" : "계속 쓰기"}
    </Button>
  {/snippet}
</Dialog>

<Dialog
  open={shown === "save"}
  onclose={stay}
  focus={() => leave}
  title={restoring ? "지난번 되돌리기가 중간에 멈췄어요" : "지난번에 파일에 태그를 쓰다가 멈췄어요"}
>
  {#if unfinished}
    <p>
      {#if restoring}
        {count(unfinished.restored)}개를 되돌렸고 {count(left)}개가 남았어요. 모든 사진은 온전해요
      {:else}
        {count(unfinished.planned)}개 중 {count(unfinished.saved)}개에 썼어요{failedFiles(
          unfinished,
        ).length > 0
          ? `. ${count(failedFiles(unfinished).length)}개에는 쓰지 못했어요`
          : ""}. 모든 사진은 온전해요
      {/if}
    </p>
    <div class="choices">
      <Button
        variant="write"
        size="l"
        disabled={working}
        onclick={() => run(() => resolve("continue"))}
      >
        {left > 0 ? `남은 ${count(left)}개 ` : ""}{restoring ? "되돌리기" : "이어 쓰기"}
      </Button>
      {#if !restoring && unfinished.saved > 0}
        <Button size="l" disabled={working} onclick={() => run(() => resolve("restore"))}>
          쓴 {count(unfinished.saved)}개 되돌리기
        </Button>
      {/if}
      <Button
        variant="ghost"
        bind:ref={leave}
        disabled={working}
        onclick={() => run(() => resolve("leave"))}
      >
        이대로 두기
      </Button>
    </div>
  {/if}
</Dialog>

<Dialog
  open={shown === "job"}
  onclose={later}
  title={first ? TITLES[first.kind as keyof typeof TITLES] : ""}
>
  {#if first}
    <p>
      {first.total === 0
        ? "지난번에 다 끝나기 전에 앱이 꺼졌어요"
        : typeof first.total === "number"
          ? `지난번에 ${count(first.done)} / ${photoCount(first.total)}까지 끝났어요`
          : "지난번에 다 읽기 전에 앱이 꺼졌어요"}{typeof first.secondsLeft === "number"
        ? `. ${leftText(first.secondsLeft)}`
        : ""}
    </p>
  {/if}
  {#snippet actions()}
    <Button onclick={later}>나중에</Button>
    <Button variant="primary" onclick={goOn}>이어서 하기</Button>
  {/snippet}
</Dialog>

<style>
  .choices {
    display: grid;
    gap: var(--sp-2);
  }
</style>
