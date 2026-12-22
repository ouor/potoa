<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Lock from "@lucide/svelte/icons/lock";
  import { diskFullWords, ERROR_WORDS } from "$lib/app/errors";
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

  /** Step 2: what is downloaded and how large it is; the rest is folded (SET-1). */
  const models = new Models();
  onMount(() => models.follow());

  let agreed = $state(false);
  /** Without it new tags are written by hand, so it can be left out. */
  let withDrafts = $state(true);

  const drafts = $derived(models.programs.find((program) => program.key === "drafts"));
  const needed = $derived(models.programs.filter((program) => program.key !== "drafts"));
  const ready = $derived(needed.length > 0 && needed.every((program) => program.ready));
  const complete = $derived(ready && (drafts?.ready ?? true));
  /** Started before with the drafts: they belong to the same bar. */
  const draftsStarted = $derived(
    drafts?.models.some(({ state }) => state.type !== "missing") ?? false,
  );
  const wanted = $derived(
    [...needed, ...(drafts && (withDrafts || draftsStarted || ready) ? [drafts] : [])].filter(
      (program) => !program.ready,
    ),
  );
  const ids = $derived(wanted.flatMap((program) => program.models.map((model) => model.info.id)));
  const bytes = $derived(wanted.reduce((sum, program) => sum + program.bytes, 0));
  const received = $derived(models.received(ids));
  const left = $derived(models.secondsLeft(bytes - received));
  const started = $derived(received > 0 || models.problem !== null);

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
    const code = models.problem;
    if (!code) return null;
    const known = code in PROBLEM_WORDS ? (code as keyof typeof PROBLEM_WORDS) : null;
    const words = known ? PROBLEM_WORDS[known] : PROBLEM_WORDS.downloadFailed;
    if (code === "diskFull") return { button: "다시 시도", ...diskFullWords(models.shortage) };
    return { ...words, title: ERROR_WORDS[code].title };
  });

  const next = () => (setup.reached ? setup.go("tags") : setup.leave("tags"));
</script>

<header>
  <h1>
    {#if ready}
      사진을 알아보는 AI가 준비됐어요
    {:else}
      사진을 알아보는 AI 받기{bytes > 0 ? ` (${bytesText(bytes, 1)})` : ""}
    {/if}
  </h1>
  <p>
    {ready
      ? "이제 인터넷이 없어도 이 PC 안에서 사진을 분석할 수 있어요"
      : "처음 한 번만, 받는 데 돈이 들지 않아요. 받은 뒤에는 인터넷이 없어도 돼요"}
  </p>
</header>

{#if models.error}
  <EmptyState icon={CloudOff} title="받을 AI 목록을 불러오지 못했어요">
    {#snippet actions()}<Button onclick={() => models.load()}>다시 시도</Button>{/snippet}
  </EmptyState>
{:else if models.list}
  <ul class="programs">
    {#each models.programs as program (program.key)}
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
  <div bind:this={details}><ProgramDetails programs={models.programs} bind:open={detailed} /></div>

  {#if models.downloading}
    <div class="download">
      <div class="line">
        <b>받는 중</b>
        <span class="sub">
          {gigabytes(received)} / {bytesText(bytes, 1)}{left === null ? "" : `, ${leftText(left)}`}
        </span>
      </div>
      <ProgressBar value={received} max={bytes} label="사진을 알아보는 AI 받기" />
      <p class="meta">끊겨도 받은 곳부터 이어서 받아요</p>
    </div>
    <div class="buttons">
      <!-- Only the drafts are left, and they can arrive later. -->
      {#if ready}{@render onward()}{/if}
      <Button size="l" onclick={() => models.cancel()}>받기 취소</Button>
    </div>
  {:else if problem}
    <Notice tone="danger" title={problem.title} text={problem.help} />
    <div class="buttons">
      {#if ready}{@render onward()}{/if}
      <Button
        variant={ready ? "secondary" : "primary"}
        size="l"
        onclick={() => models.download(ids)}
      >
        {problem.button}
      </Button>
      <Button
        variant="ghost"
        size="l"
        disabled={models.choosing}
        onclick={() => models.chooseFile()}
      >
        미리 받은 파일 고르기
      </Button>
    </div>
  {:else if ready}
    {#if !complete && drafts}
      <Notice
        title="새 태그 초안 쓰기는 아직 없어요"
        text="없어도 새 태그를 직접 적어 만들 수 있어요"
      >
        {#snippet actions()}
          <Button size="s" onclick={() => models.download(ids)}>{bytesText(bytes, 1)} 받기</Button>
        {/snippet}
      </Notice>
    {/if}
    <div class="buttons">{@render onward()}</div>
  {:else}
    <div class="choices">
      {#if drafts && !drafts.ready && !draftsStarted}
        <Checkbox
          checked={withDrafts}
          onchange={(on) => (withDrafts = on)}
          help="말로 적으면 새 태그의 초안을 써 줘요. 빼면 직접 적어서 만들어요"
        >
          새 태그 초안 쓰기도 받기 ({bytesText(drafts.bytes, 1)})
        </Checkbox>
      {/if}
      <div class="agree">
        <Checkbox checked={agreed} onchange={(on) => (agreed = on)}>
          받을 AI의 라이선스를 읽었고 동의해요
        </Checkbox>
        <LinkButton onclick={showLicenses}>라이선스 보기</LinkButton>
      </div>
    </div>
    <div class="note">
      <Lock size={18} strokeWidth={1.75} />
      <div>사진은 이 PC 밖으로 나가지 않아요</div>
    </div>
    <div>
      <div class="buttons">
        <Button variant="primary" size="l" disabled={!agreed} onclick={() => models.download(ids)}>
          {started
            ? `이어받기 (${gigabytes(received)} / ${bytesText(bytes, 1)})`
            : `${bytesText(bytes, 1)} 받기`}
        </Button>
        <Button
          variant="ghost"
          size="l"
          disabled={models.choosing}
          onclick={() => models.chooseFile()}
        >
          미리 받은 파일 고르기
        </Button>
      </div>
      {#if !agreed}<p class="meta why">라이선스에 동의하면 받을 수 있어요</p>{/if}
    </div>
  {/if}
{/if}

{#snippet onward()}
  <Button variant="primary" size="l" onclick={next}>
    {setup.reached ? "다음" : "태그 화면으로"}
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

  .choices {
    display: grid;
    gap: var(--sp-2);
  }

  .why {
    margin-top: var(--sp-2);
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
