<script lang="ts">
  import { allowFaces, findFaces } from "$lib/app/faces";
  import { settings } from "$lib/app/settings.svelte";
  import Button from "$lib/ui/Button.svelte";

  /** Asks once whether to look for faces. Until then no photo is looked at (PPL-10). */
  const answer = $derived(settings.current?.facesEnabled ?? null);
  /** What was answered on an earlier visit is not repeated. */
  let asked = $state(false);
  $effect.pre(() => {
    if (settings.current && answer === null) asked = true;
  });

  let working = $state(false);
  let result = $state<HTMLElement | null>(null);
  // The buttons are gone as soon as there is an answer, also while the start still goes on.
  $effect(() => {
    if (working) result?.focus();
  });
  async function choose(finds: boolean) {
    working = true;
    if (finds) await findFaces();
    else await allowFaces(false);
    working = false;
  }
</script>

{#if asked}
  <section>
    {#if answer === null}
      <div>
        <h2>사람도 찾을까요?</h2>
        <p class="sub">얼굴 정보는 이 PC에만 있고 설정에서 모두 지울 수 있어요</p>
      </div>
      <div class="buttons">
        <Button disabled={working} onclick={() => choose(true)}>얼굴 찾기</Button>
        <Button disabled={working} onclick={() => choose(false)}>안 찾기</Button>
      </div>
    {:else}
      <p bind:this={result} tabindex="-1">
        <b>{answer ? "얼굴도 찾을게요." : "얼굴은 찾지 않을게요."}</b>
        <span class="sub">
          {answer ? "찾은 얼굴은 인물 화면에 모여요" : "인물 화면에서 언제든 시작할 수 있어요"}
        </span>
      </p>
    {/if}
  </section>
{/if}

<style>
  section {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3) var(--sp-6);
    padding: var(--sp-4);
    border-radius: var(--r-m);
    background: var(--surface-1);
  }

  h2 {
    margin-bottom: var(--sp-1);
  }

  p:focus {
    outline: 0;
  }
</style>
