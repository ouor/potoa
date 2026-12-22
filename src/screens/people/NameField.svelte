<script lang="ts">
  import { commands, type ClusterCard, type PersonCard, type PersonId } from "$lib/api";
  import { offerBack } from "$lib/app/changes";
  import { attempt } from "$lib/app/library.svelte";
  import { calledText, josa, photoCount } from "$lib/text";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { nameError } from "./groups";

  /** The name of one group: Enter saves it and goes on to the next. */
  type Props = {
    cluster: Pick<ClusterCard, "id" | "photos" | "cover">;
    people: PersonCard[];
    /** After saving, with the element to find the next field from. */
    onnamed: (field: HTMLElement | null, person: PersonId) => void;
    /** The name belongs to somebody: ask whether they are the same. */
    ontaken: (person: PersonId, field: HTMLElement | null) => void;
  };
  let { cluster, people, onnamed, ontaken }: Props = $props();

  let text = $state("");
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);
  let focused = $state(false);
  let working = false;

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
    const outcome = await attempt(
      commands.nameGroup(
        { group: { type: "cluster", id: cluster.id }, faces: [cluster.cover] },
        typed,
      ),
    );
    working = false;
    if (!outcome) return;
    if (outcome.type === "taken") return ontaken(outcome.by, field);
    onnamed(field, outcome.person);
    offerBack(outcome.change, `${calledText(typed)} 이름을 붙였어요`);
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
    onfocus={() => (focused = true)}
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
        <LinkButton onclick={() => ontaken(same.id, field)}>합치기</LinkButton>
      {:else if likely.length > 0}
        {#each likely as person (person.id)}
          <LinkButton onclick={() => ontaken(person.id, field)}>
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
