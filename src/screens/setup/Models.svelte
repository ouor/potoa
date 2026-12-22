<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Lock from "@lucide/svelte/icons/lock";
  import { diskFullWords, ERROR_WORDS } from "$lib/app/errors";
  import { navigation } from "$lib/app/navigation.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { bytesText, gigabytes, leftText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import CloudOff from "@lucide/svelte/icons/cloud-off";
  import { onMount, tick } from "svelte";
  import ProgramDetails from "./ProgramDetails.svelte";
  import { Models, sizeOf } from "./programs.svelte";

  /**
   * Step 2: only what the app cannot do without. The AI that drafts new tags is offered
   * where a draft is wanted and in the settings, and has this screen for itself (SET-1).
   */
  const models = new Models();
  onMount(() => models.follow());

  let agreed = $state(false);

  const programs = $derived(
    models.programs.filter((program) => (program.key === "drafts") === setup.forDrafts),
  );
  const ready = $derived(programs.length > 0 && programs.every((program) => program.ready));
  const wanted = $derived(programs.filter((program) => !program.ready));
  const files = $derived(wanted.flatMap((program) => program.models));
  const ids = $derived(files.map((model) => model.info.id));
  const downloading = $derived(files.some(({ state }) => state.type === "downloading"));
  const stopped = $derived(
    downloading
      ? undefined
      : files.flatMap(({ state }) => (state.type === "stopped" && state.problem ? [state] : []))[0],
  );
  const bytes = $derived(wanted.reduce((sum, program) => sum + program.bytes, 0));
  const received = $derived(models.received(ids));
  const left = $derived(models.secondsLeft(bytes - received));
  const started = $derived(received > 0);

  /** Name, source and license, which most people pass over. */
  let detailed = $state(false);
  let details = $state<HTMLElement | null>(null);
  async function showLicenses() {
    detailed = true;
    await tick();
    details?.querySelector("button")?.focus();
  }

  const PROBLEM_WORDS = {
    downloadFailed: { button: "이어받기", help: "받은 곳부터 이어서 받을 수 있어요" },
    checksumMismatch: { button: "다시 받기", help: "잘못된 파일은 지웠어요" },
  };
  const problem = $derived.by(() => {
    const code = stopped?.problem;
    if (!code) return null;
    const known = code in PROBLEM_WORDS ? (code as keyof typeof PROBLEM_WORDS) : null;
    const words = known ? PROBLEM_WORDS[known] : PROBLEM_WORDS.downloadFailed;
    if (code === "diskFull")
      return { button: "다시 시도", ...diskFullWords(stopped?.shortage ?? null) };
    return { ...words, title: ERROR_WORDS[code].title };
  });

  function next() {
    if (setup.forDrafts) setup.leave(navigation.screen);
    else if (setup.reached) setup.go("tags");
    else setup.leave("tags");
  }

  const words = $derived(
    setup.forDrafts
      ? {
          title: "새 태그의 초안을 쓰는 AI",
          why: "말로 적으면 새 태그의 초안을 써 줘요. 없어도 직접 적어 만들 수 있어요",
          ready: "이제 말로 적으면 새 태그의 초안을 써 줘요",
        }
      : {
          title: "사진을 알아보는 AI",
          why: "사진에 무엇이 있는지 알아보고 얼굴을 찾는 데 필요한 파일이에요",
          ready: "이제 인터넷이 없어도 이 PC 안에서 사진을 분석할 수 있어요",
        },
  );
</script>

<header>
  <h1>{ready ? `${words.title}가 준비됐어요` : `${words.title} 받기`}</h1>
  <p>{ready ? words.ready : words.why}</p>
  {#if !ready && bytes > 0}
    <p>
      <b>{bytesText(bytes, 1)}</b>를 처음 한 번만 받아요. 돈이 들지 않고, 받은 뒤에는 인터넷이
      없어도 돼요
    </p>
  {/if}
</header>

{#if models.error}
  <EmptyState icon={CloudOff} title="받을 AI 목록을 불러오지 못했어요">
    {#snippet actions()}<Button onclick={() => models.load()}>다시 시도</Button>{/snippet}
  </EmptyState>
{:else if models.list}
  {#if downloading}
    <div class="download">
      <div class="line">
        <b>받는 중</b>
        <span class="sub">
          {gigabytes(received)} / {bytesText(bytes, 1)}{left === null ? "" : `, ${leftText(left)}`}
        </span>
      </div>
      <ProgressBar value={received} max={bytes} label="{words.title} 받기" />
      <p class="meta">끊겨도 받은 곳부터 이어서 받아요</p>
    </div>
    <div class="buttons">
      <Button size="l" onclick={() => models.cancel()}>받기 취소</Button>
    </div>
  {:else if problem}
    <Notice tone="danger" title={problem.title} text={problem.help} />
    <div class="buttons">
      <Button variant="primary" size="l" onclick={() => models.download(ids)}>
        {problem.button}
      </Button>
    </div>
  {:else if ready}
    <div class="buttons">{@render onward()}</div>
  {:else}
    <div class="agree">
      <Checkbox checked={agreed} onchange={(on) => (agreed = on)}>
        받을 AI의 라이선스를 읽었고 동의해요
      </Checkbox>
      <LinkButton onclick={showLicenses}>라이선스 보기</LinkButton>
    </div>
    <div class="buttons get">
      <Button variant="primary" size="l" disabled={!agreed} onclick={() => models.download(ids)}>
        {started
          ? `이어받기 (${gigabytes(received)} / ${bytesText(bytes, 1)})`
          : `${bytesText(bytes, 1)} 받기`}
      </Button>
      {#if !agreed}<span class="meta">라이선스에 동의하면 받을 수 있어요</span>{/if}
    </div>
    <div class="note">
      <Lock size={18} strokeWidth={1.75} />
      <div>사진은 이 PC 밖으로 나가지 않아요</div>
    </div>
  {/if}

  <ul class="programs">
    {#each programs as program (program.key)}
      <li>
        <b>{program.does}</b>
        {#if program.ready}
          <span class="ready"><Check size={16} strokeWidth={2.25} />준비됨</span>
        {:else}
          <span>{sizeOf(program)}</span>
        {/if}
      </li>
    {/each}
  </ul>
  <div bind:this={details}><ProgramDetails {programs} bind:open={detailed} /></div>
  {#if !ready && !downloading}
    <div class="line own">
      <Button size="s" disabled={models.choosing} onclick={() => models.chooseFile()}>
        미리 받은 파일 고르기
      </Button>
      <span class="meta">다른 PC에서 받은 파일을 쓸 수 있어요</span>
    </div>
  {/if}
{/if}

{#snippet onward()}
  <Button variant="primary" size="l" onclick={next}>
    {setup.forDrafts ? "돌아가기" : setup.reached ? "다음" : "태그 화면으로"}
  </Button>
{/snippet}

<style>
  .ready {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--accent);
  }

  .download {
    display: grid;
    gap: var(--sp-2);
  }

  .line {
    display: flex;
    justify-content: space-between;
  }

  .get {
    align-items: center;
  }

  .own {
    justify-content: flex-start;
    align-items: center;
    gap: var(--sp-3);
  }

  .programs {
    border-block: 1px solid var(--line);
  }

  .programs li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 48px;
  }

  .programs li + li {
    border-top: 1px solid var(--line);
  }

  .agree {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
</style>
