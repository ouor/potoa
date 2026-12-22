<script lang="ts">
  import {
    commands,
    type ClusterCard,
    type ClusterId,
    type PersonCard,
    type PersonId,
    type PhotoId,
  } from "$lib/api";
  import { offerBack } from "$lib/app/changes";
  import { attempt, library } from "$lib/app/library.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { calledText, josa, photoCount } from "$lib/text";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { groupOf, nameError } from "./groups";

  /** The name of one group: Enter saves it and goes on to the next. */
  type Props = {
    cluster: ClusterCard;
    people: PersonCard[];
    /** After saving, with the element to find the next field from. */
    onnamed: (field: HTMLElement | null, person: PersonId) => void;
    /** The name belongs to somebody: ask whether they and this group are the same. */
    ontaken: (person: PersonId, group: ClusterId, field: HTMLElement | null) => void;
    /** Keeps the card as it is while a name is typed, until the returned function is called. */
    hold: (cluster: ClusterId) => () => void;
  };
  let { cluster, people, onnamed, ontaken, hold }: Props = $props();

  let text = $state("");
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let focused = $state(false);
  let working = false;
  /** The card is about to go. */
  let named = $state(false);

  const busy = $derived(!named && (focused || text !== ""));
  const id = $derived(cluster.id);
  $effect(() => (busy ? hold(id) : undefined));

  /** The photo of the face on screen, asked for before anything can change. */
  let origin: { face: number; photo: Promise<PhotoId | null> } | null = null;
  function findPhoto(): Promise<PhotoId | null> {
    const face = cluster.cover;
    if (origin?.face !== face) {
      const photo = commands.getGroup({ type: "cluster", id: cluster.id }).then((answer) => {
        if (answer.status === "error") return null;
        return answer.data.faces.find((each) => each.face === face)?.photo ?? null;
      });
      origin = { face, photo };
    }
    return origin.photo;
  }

  /** The name is for the face on screen, in whatever group it is by now. */
  async function findGroup(): Promise<ClusterId | null> {
    const photo = await findPhoto();
    const group = photo === null ? null : await groupOf(cluster.cover, photo);
    if (group !== null) return group;
    named = true;
    say("그사이 바뀐 얼굴이에요. 목록에서 다시 확인해 주세요");
    library.changed(false);
    return null;
  }

  async function merge(person: PersonId) {
    const group = await findGroup();
    if (group !== null) ontaken(person, group, field);
  }

  const typed = $derived(text.trim());
  const same = $derived(people.find((person) => person.name === typed));
  /** Existing names only; accounts are not people. */
  const likely = $derived(
    typed === "" || same ? [] : people.filter((p) => p.name.startsWith(typed)).slice(0, 2),
  );

  async function save() {
    if (working || typed === "") return;
    error = nameError(typed);
    if (error) return;
    working = true;
    const name = typed;
    const group = await findGroup();
    const outcome =
      group === null
        ? undefined
        : await attempt(
            commands.nameGroup(
              { group: { type: "cluster", id: group }, faces: [cluster.cover] },
              name,
            ),
          );
    working = false;
    if (!outcome || group === null) return;
    if (outcome.type === "taken") return ontaken(outcome.by, group, field);
    named = true;
    onnamed(field, outcome.person);
    offerBack(outcome.change, `${calledText(name)} 이름을 붙였어요`);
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
      void findPhoto();
    }}
    onblur={() => (focused = false)}
    oninput={() => (error = null)}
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
