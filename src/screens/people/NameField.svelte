<script lang="ts">
  import {
    CommandError,
    commands,
    type ClusterCard,
    type ClusterId,
    type PersonCard,
    type PersonId,
  } from "$lib/api";
  import { offerBack } from "$lib/app/changes";
  import { library } from "$lib/app/library.svelte";
  import { sayError } from "$lib/app/toasts.svelte";
  import { calledText, josa, photoCount } from "$lib/text";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { nameError, sayGone, SeenFace } from "./groups";

  /**
   * The name of one group: Enter saves it and goes on to the next. What is typed belongs to
   * the face first seen here, whatever its group becomes. It is never passed to another.
   */
  type Props = {
    cluster: ClusterCard;
    people: PersonCard[];
    /** After saving, with the element to find the next field from. */
    onnamed: (field: HTMLElement | null) => void;
    /** The name belongs to somebody: ask whether they and this group are the same. */
    ontaken: (person: PersonId, group: ClusterId, field: HTMLElement | null) => void;
    /** The face is somebody by now, so what was typed is gone. */
    ongone: () => void;
    /**
     * Keeps the card as it is while the field belongs to its face, until the returned
     * function is called. `forget` empties the field when the group is dealt with elsewhere.
     */
    hold: (cluster: ClusterId, forget: () => void) => () => void;
  };
  let { cluster, people, onnamed, ontaken, ongone, hold }: Props = $props();

  let text = $state("");
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let focused = $state(false);
  let working = false;

  /** The face this field belongs to, from the focus until it is left empty or done. */
  let seen = $state.raw<SeenFace | null>(null);
  const id = $derived(cluster.id);
  $effect(() => (seen ? hold(id, forget) : undefined));

  function bind() {
    if (seen) return;
    seen = new SeenFace(cluster.cover);
    // Asked again when it is needed, and only then worth a word.
    seen.findPhoto(cluster.id).catch(() => {});
  }
  function forget() {
    seen = null;
    text = "";
    error = null;
  }

  /** The group of the face now. `null`: there is none, or it could not be read. */
  async function findGroup(face: SeenFace): Promise<ClusterId | null> {
    try {
      const group = await face.group(cluster.id);
      if (group !== null) return group;
      forget();
      sayGone();
      library.changed(false);
      ongone();
    } catch (error) {
      sayError(error);
    }
    return null;
  }

  async function merge(person: PersonId) {
    if (!seen) return;
    const group = await findGroup(seen);
    if (group !== null) ontaken(person, group, field);
  }

  const typed = $derived(text.trim());
  const same = $derived(people.find((person) => person.name === typed));
  /** Existing names only; accounts are not people. */
  const likely = $derived(
    typed === "" || same ? [] : people.filter((p) => p.name.startsWith(typed)).slice(0, 2),
  );

  async function save() {
    if (working || !seen || typed === "") return;
    error = nameError(typed);
    if (error) return;
    working = true;
    await give(seen, typed);
    working = false;
  }

  async function give(face: SeenFace, name: string) {
    const group = await findGroup(face);
    if (group === null) return;
    const answer = await commands.nameGroup(
      { group: { type: "cluster", id: group }, faces: [face.face] },
      name,
    );
    if (answer.status === "error") {
      // The groups changed on the way: the name stays only if the face still needs one.
      if (answer.error.code === "stale" && (await findGroup(face)) === null) return;
      return sayError(new CommandError(answer.error));
    }
    if (answer.data.type === "taken") return ontaken(answer.data.by, group, field);
    forget();
    onnamed(field);
    offerBack(answer.data.change, `${calledText(name)} 이름을 붙였어요`);
  }
</script>

<div class="name">
  <TextField
    bind:ref={field}
    bind:value={text}
    aria-label="이 사람의 이름, 사진 {photoCount(cluster.photos)}"
    placeholder="이름"
    maxlength={20}
    {error}
    data-name-field
    onfocus={() => {
      focused = true;
      bind();
    }}
    onblur={() => {
      focused = false;
      if (text === "") forget();
    }}
    oninput={() => {
      error = null;
      bind();
    }}
    onkeydown={(event) => {
      if (event.key !== "Enter" || event.isComposing) return;
      event.preventDefault();
      void save();
    }}
  />
  {#if !error}
    <span class="meta">
      {#if same}
        이미 있는 이름이에요
        <LinkButton onclick={() => merge(same.id)}>합치기</LinkButton>
      {:else if likely.length > 0}
        {#each likely as person (person.id)}
          <LinkButton onclick={() => merge(person.id)}>
            {josa(person.name, "이에요/예요")}
          </LinkButton>
        {/each}
      {:else if focused}
        Enter를 누르면 저장돼요
      {:else}
        사진 {photoCount(cluster.photos)}
      {/if}
    </span>
  {/if}
</div>

<style>
  .name {
    display: grid;
    flex: 1;
    gap: var(--sp-1);
    min-width: 0;
  }

  .meta :global(button) {
    margin-right: var(--sp-2);
    font-size: inherit;
  }
</style>
