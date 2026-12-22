<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { ERROR_WORDS } from "$lib/app/errors";
  import { setup } from "$lib/app/setup.svelte";
  import { bytesText, gigabytes } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import { onMount } from "svelte";
  import ProgramDetails from "../setup/ProgramDetails.svelte";
  import { Models, sizeOf, type Program } from "../setup/programs.svelte";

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
          <p class="meta">{sizeOf(program)}</p>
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
          <Button size="s" onclick={() => setup.openModels(program.key === "drafts")}>받기</Button>
        {/if}
      </li>
    {/each}
    {#if models.programs.some((program) => !program.ready)}
      <li>
        <Button disabled={models.choosing} onclick={() => models.chooseFile()}>
          미리 받은 파일 고르기
        </Button>
        <span class="meta">다른 PC에서 받은 파일을 쓸 수 있어요</span>
      </li>
    {/if}
    {#if models.programs.length > 0}
      <li class="details"><ProgramDetails programs={models.programs} /></li>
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

  .details {
    display: block;
  }

  .ready {
    color: var(--accent);
  }

  .problem {
    color: var(--danger);
  }
</style>
