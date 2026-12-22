<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { commands } from "$lib/api";
  import { ERROR_WORDS } from "$lib/app/errors";
  import { attempt } from "$lib/app/library.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { bytesText, gigabytes, josa } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import { onMount } from "svelte";
  import { Models, type Program } from "../setup/programs.svelte";

  const models = new Models();
  onMount(() => models.follow());

  const ids = (program: Program) => program.models.map((model) => model.info.id);
  function stateOf(program: Program) {
    const states = program.models.map((model) => model.state);
    if (program.ready) return { is: "ready" } as const;
    if (states.some((state) => state.type === "downloading")) return { is: "downloading" } as const;
    for (const state of states) {
      if (state.type === "stopped") return { is: "stopped", problem: state.problem } as const;
    }
    return { is: "missing" } as const;
  }

  let registering = $state(false);
  async function chooseFile() {
    registering = true;
    const id = await attempt(commands.chooseModelFile());
    registering = false;
    await models.load();
    const model = models.list?.find((candidate) => candidate.info.id === id);
    if (model) say(`${josa(model.info.name, "을/를")} 쓸 수 있어요`);
  }
</script>

{#if models.error}
  <div class="failed">
    <span class="sub">목록을 불러오지 못했어요</span>
    <Button size="s" onclick={() => models.load()}>다시 시도</Button>
  </div>
{:else}
  <ul class="list">
    {#each models.programs as program (program.key)}
      {const state = $derived(stateOf(program))}
      <li>
        <div class="grow">
          <b>{program.does}</b>
          <p class="meta">
            {program.models.map((model) => model.info.name).join(", ")}, {bytesText(program.bytes)}
          </p>
        </div>
        {#if state.is === "ready"}
          <span class="mark ready"><Check size={16} strokeWidth={2.25} />준비됨</span>
        {:else if state.is === "downloading"}
          <span class="sub">
            받는 중 {gigabytes(models.received(ids(program)), 2)} / {bytesText(program.bytes)}
          </span>
          <Button size="s" onclick={() => models.cancel()}>받기 취소</Button>
        {:else if state.is === "stopped"}
          {#if state.problem}
            <span class="mark problem">
              <TriangleAlert size={16} strokeWidth={1.75} />{ERROR_WORDS[state.problem].title}
            </span>
          {:else}<span class="sub">받다가 멈췄어요</span>{/if}
          <Button size="s" onclick={() => models.download(ids(program))}>
            {state.problem === "checksumMismatch" ? "다시 받기" : "이어받기"}
          </Button>
        {:else}
          <span class="sub">아직 없어요</span>
          <!-- Asks for the licenses first. -->
          <Button size="s" onclick={() => setup.openModels()}>받기</Button>
        {/if}
      </li>
    {/each}
    {#if models.programs.some((program) => !program.ready)}
      <li>
        <Button disabled={registering} onclick={chooseFile}>미리 받은 파일 고르기</Button>
        <span class="meta">다른 PC에서 받은 파일을 쓸 수 있어요</span>
      </li>
    {/if}
  </ul>
{/if}

<style>
  .mark,
  .failed {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }

  .failed {
    gap: var(--sp-3);
  }

  .ready {
    color: var(--accent);
  }

  .problem {
    color: var(--danger);
  }
</style>
