<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import type { SetupStep } from "$lib/api";
  import { APP_NAME } from "$lib/app/name";
  import { navigation } from "$lib/app/navigation.svelte";
  import { setup, stepIndex, STEPS } from "$lib/app/setup.svelte";
  import Button from "$lib/ui/Button.svelte";
  import type { Component } from "svelte";
  import Folders from "./Folders.svelte";
  import Models from "./Models.svelte";
  import Tags from "./Tags.svelte";
  import Trial from "./Trial.svelte";

  /** The first run (S1): one question at a time, without the menu. */
  const pages: Record<SetupStep, Component> = {
    folder: Folders,
    models: Models,
    tags: Tags,
    trial: Trial,
    apply: Trial,
  };
  const Page = $derived(pages[setup.viewing]);
  const viewing = $derived(stepIndex(setup.viewing));
  const reached = $derived(setup.reached ? stepIndex(setup.reached) : -1);

  let body = $state<HTMLElement | null>(null);
  let shown: SetupStep | null = null;
  // A new question is read out, and the keyboard starts there.
  $effect(() => {
    const changed = shown !== null && shown !== setup.viewing;
    shown = setup.viewing;
    if (changed) body?.focus({ preventScroll: true });
  });
</script>

<div class="setup">
  <aside data-area>
    <div class="brand">{APP_NAME}</div>
    {#if setup.reached && !setup.forDrafts}
      <ol aria-label="시작하기 단계">
        {#each STEPS as { step, name }, i (step)}
          {const done = $derived(i < reached && i !== viewing)}
          <li class={{ on: i === viewing, done }} aria-current={i === viewing ? "step" : undefined}>
            {#snippet label()}
              <span class="number">
                {#if done}<Check size={16} strokeWidth={2.25} aria-label="끝냄" />{:else}{i +
                    1}{/if}
              </span>
              {name}
            {/snippet}
            {#if i <= reached && i !== viewing && step !== "apply"}
              <button onclick={() => setup.go(step)}>{@render label()}</button>
            {:else}
              <span class="step">{@render label()}</span>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}
    <div class="leave">
      {#if setup.forDrafts}
        <Button variant="ghost" onclick={() => setup.leave(navigation.screen)}>돌아가기</Button>
      {:else}
        <Button variant="ghost" onclick={() => setup.leave()}>
          {setup.reached ? "나중에 하고 사진 보기" : "사진으로 돌아가기"}
        </Button>
      {/if}
    </div>
  </aside>
  <main data-area bind:this={body} tabindex="-1" aria-label={STEPS[viewing]?.name}>
    <div class="page"><Page /></div>
  </main>
</div>

<style>
  .setup {
    display: grid;
    grid-template-columns: 264px minmax(0, 1fr);
    height: 100%;
  }

  aside {
    display: flex;
    flex-direction: column;
    padding: var(--sp-8) var(--sp-6);
    background: var(--surface-1);
  }

  .brand {
    padding-bottom: var(--sp-6);
    font-size: var(--fs-16);
    line-height: var(--lh-16);
    font-weight: var(--fw-strong);
  }

  .step,
  li button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: calc(100% + 2 * var(--sp-2));
    height: 48px;
    margin: 0 calc(-1 * var(--sp-2));
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--r-m);
    background: none;
    color: var(--text-3);
    text-align: start;
  }

  li button {
    color: var(--text-2);
  }

  li button:hover {
    background: var(--surface-2);
  }

  .number {
    display: grid;
    place-items: center;
    flex: none;
    width: 26px;
    height: 26px;
    border: 1.5px solid var(--line-strong);
    border-radius: 50%;
    font-size: var(--fs-13);
    font-weight: var(--fw-strong);
  }

  .on .step {
    color: var(--text);
    font-weight: var(--fw-strong);
  }

  .on .number {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .done .number {
    border-color: var(--accent);
    color: var(--accent);
  }

  .leave {
    margin: auto 0 0 -14px;
  }

  main {
    overflow: auto;
    outline: 0;
  }

  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    max-width: 760px;
    padding: var(--sp-12) var(--sp-12) var(--sp-6);
  }

  /* The title and its line of explanation, and the row of buttons, of every step. */
  .page > :global(header) {
    display: grid;
    gap: var(--sp-2);
  }

  .page > :global(header > p) {
    color: var(--text-2);
  }

  .page :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
  }

  .page :global(.note) {
    display: flex;
    gap: var(--sp-3);
    padding: 14px var(--sp-4);
    border-radius: var(--r-m);
    background: var(--surface-1);
  }

  .page :global(.note > svg) {
    flex: none;
    margin-top: 2px;
    color: var(--text-2);
  }

  .page :global(table) {
    width: 100%;
    border-collapse: collapse;
  }

  .page :global(:is(th, td)) {
    padding: 10px var(--sp-3) 10px 0;
    border-bottom: 1px solid var(--line);
    text-align: start;
    vertical-align: top;
  }

  .page :global(th) {
    color: var(--text-3);
    font-size: var(--fs-13);
    font-weight: var(--fw-normal);
    white-space: nowrap;
  }

  .page :global(:is(th, td):last-child) {
    padding-right: 0;
    text-align: end;
    white-space: nowrap;
  }
</style>
