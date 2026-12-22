<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Lock from "@lucide/svelte/icons/lock";
  import { commands, type License, type Model } from "$lib/api";
  import { ERROR_WORDS } from "$lib/app/errors";
  import { attempt } from "$lib/app/library.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { bytesText, durationText, gigabytes, josa } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import CloudOff from "@lucide/svelte/icons/cloud-off";
  import { onMount } from "svelte";
  import { Models, type Program } from "./programs.svelte";

  /** Step 2: what is downloaded, from where and under which license (SET-1). */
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

  const site = (address: string) =>
    address.replace(/^https?:\/\/(www\.)?/, "").replaceAll("/", "/\u200b");
  const names = (program: Program) => program.models.map((model) => model.info.name);
  function sizeNote(program: Program): string | null {
    const extra = program.models.find((model) => model.info.id === "decisionProjector");
    return extra ? `이미지 처리 파일 ${bytesText(extra.info.bytes)} 포함` : null;
  }
  /** Each license once. */
  const licenses = (program: Program) => [
    ...new Map(program.models.map((model) => [model.info.license, model])).values(),
  ];

  /** Rounded up, so that making this much room is enough. */
  const roomText = (bytes: number) => bytesText(Math.ceil(bytes / 1e8) * 1e8, 1);
  const PROBLEM_WORDS = {
    downloadFailed: { button: "이어받기", help: "받은 곳부터 이어서 받을 수 있어요" },
    checksumMismatch: { button: "다시 받기", help: "잘못된 파일은 지웠어요" },
  };
  const problem = $derived.by(() => {
    const code = models.problem;
    if (!code) return null;
    const known = code in PROBLEM_WORDS ? (code as keyof typeof PROBLEM_WORDS) : null;
    const words = known ? PROBLEM_WORDS[known] : PROBLEM_WORDS.downloadFailed;
    if (code !== "diskFull") return { ...words, title: ERROR_WORDS[code].title };
    const { drive, missing } = models.shortage ?? {};
    return {
      ...words,
      title: missing ? `저장 공간이 ${roomText(missing)} 모자라요` : "저장 공간이 모자라요",
      help: `${drive ? `${drive.replace(":", "")} 드라이브를` : "드라이브를"} 비운 뒤 이어받으세요`,
    };
  });

  let registering = $state(false);
  async function chooseFile() {
    registering = true;
    const id = await attempt(commands.chooseModelFile());
    registering = false;
    await models.load();
    const model = models.list?.find((candidate) => candidate.info.id === id);
    if (model) say(`${josa(model.info.name, "을/를")} 쓸 수 있어요`);
  }

  // The text of a license

  let reading = $state.raw<Model["info"] | null>(null);
  let text = $state.raw<License | null | "loading">(null);
  async function read(info: Model["info"]) {
    reading = info;
    text = "loading";
    const answer = await commands.listLicenses();
    if (reading !== info) return;
    const all = answer.status === "ok" ? answer.data : [];
    text =
      all.find((each) => info.name.startsWith(each.name) && each.license === info.license) ??
      all.find((each) => each.license === info.license) ??
      null;
  }

  const next = () => (setup.reached ? setup.go("tags") : setup.leave("tags"));
</script>

<header>
  <h1>{ready ? "분석 프로그램이 준비됐어요" : "분석 프로그램을 받을까요?"}</h1>
  <p>
    {ready
      ? "이제 인터넷이 없어도 이 PC 안에서 사진을 분석할 수 있어요"
      : "사진을 이 PC 안에서 분석하려면 처음 한 번만 받으면 돼요"}
  </p>
</header>

{#if models.error}
  <EmptyState icon={CloudOff} title="분석 프로그램 목록을 불러오지 못했어요">
    {#snippet actions()}<Button onclick={() => models.load()}>다시 시도</Button>{/snippet}
  </EmptyState>
{:else if models.list}
  <table>
    <thead>
      <tr><th>이름</th><th>하는 일</th><th>출처</th><th>라이선스</th><th>용량</th></tr>
    </thead>
    <tbody>
      {#each models.programs as program (program.key)}
        {const note = $derived(sizeNote(program))}
        <tr>
          <td>
            <b>
              {names(program)[0]}{program.key === "faces" ? `, ${names(program)[1] ?? ""}` : ""}
            </b>
            {#if note}<div class="meta">{note}</div>{/if}
          </td>
          <td class="does">{program.does}</td>
          <td class="source">{site(program.models[0]?.info.source ?? "")}</td>
          <td>
            {#each licenses(program) as model, i (model.info.id)}{i > 0 ? ", " : ""}<LinkButton
                onclick={() => read(model.info)}
              >
                {model.info.license}
              </LinkButton>{/each}
          </td>
          <td>
            {#if program.ready}
              <span class="ready"><Check size={16} strokeWidth={2.25} />준비됨</span>
            {:else}
              {bytesText(program.bytes)}
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  {#if models.downloading}
    <div class="download">
      <div class="line">
        <b>받는 중</b>
        <span class="sub">
          {gigabytes(received)} / {bytesText(bytes, 1)}{left === null
            ? ""
            : `, ${durationText(left)} ${left < 60 ? "끝나요" : "남음"}`}
        </span>
      </div>
      <ProgressBar value={received} max={bytes} label="분석 프로그램 받기" />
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
      <Button variant="ghost" size="l" disabled={registering} onclick={chooseFile}>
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
      <Checkbox checked={agreed} onchange={(on) => (agreed = on)}>
        받을 프로그램의 라이선스를 읽었고 동의해요
      </Checkbox>
    </div>
    <div class="note">
      <Lock size={18} strokeWidth={1.75} />
      <div>받을 때만 인터넷을 써요. 사진이나 사진 정보는 보내지 않아요</div>
    </div>
    <div>
      <div class="buttons">
        <Button variant="primary" size="l" disabled={!agreed} onclick={() => models.download(ids)}>
          {started
            ? `이어받기 (${gigabytes(received)} / ${bytesText(bytes, 1)})`
            : `${bytesText(bytes, 1)} 받기`}
        </Button>
        <Button variant="ghost" size="l" disabled={registering} onclick={chooseFile}>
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

<Dialog
  open={reading !== null}
  wide
  onclose={() => (reading = null)}
  title={reading?.license ?? "라이선스"}
>
  {#if reading}
    <p class="sub">{reading.name}, {site(reading.source)}</p>
    {#if text === "loading"}
      <p class="sub">불러오는 중</p>
    {:else if text}
      <!-- Long texts scroll with the keyboard. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre tabindex="0">{text.text}</pre>
    {:else}
      <p>전문은 위 주소에서 볼 수 있어요</p>
    {/if}
  {/if}
  {#snippet actions()}<Button onclick={() => (reading = null)}>닫기</Button>{/snippet}
</Dialog>

<style>
  .does {
    white-space: nowrap;
  }

  .source {
    max-width: 190px;
  }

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

  pre {
    max-height: 50vh;
    margin: 0;
    padding: var(--sp-4);
    overflow: auto;
    border-radius: var(--r-m);
    background: var(--surface-1);
    font: inherit;
    font-size: var(--fs-13);
    line-height: var(--lh-13);
    white-space: pre-wrap;
  }
</style>
