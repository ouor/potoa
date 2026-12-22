<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import {
    commands,
    type FaceId,
    type FaceQuestion,
    type PersonId,
    type PhotoDetail,
  } from "$lib/api";
  import { Answers } from "$lib/app/answers.svelte";
  import { change } from "$lib/app/changes";
  import { library } from "$lib/app/library.svelte";
  import { josa } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FaceImage from "$lib/ui/FaceImage.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import PersonPicker from "$lib/ui/PersonPicker.svelte";
  import StatusMark from "$lib/ui/StatusMark.svelte";
  import { DropdownMenu } from "bits-ui";
  import { given, nameFace, peopleIn } from "./people";

  /** Everyone in the photo, then the faces nobody has a name for. */
  type Props = {
    detail: PhotoDetail;
    /** The same while it is about the photo on screen: only then it takes answers. */
    shown: PhotoDetail | null;
    /** What `library.made` was when it was asked for. */
    asOf: number;
    /** The face the pointer is on, in the photo or in the list. */
    near: FaceId | null;
  };
  let { detail, shown, asOf, near = $bindable() }: Props = $props();
  let section = $state<HTMLElement | null>(null);

  let changing = $state<number | null>(null);
  /** Chosen in the menu; the picker opens once the menu has given the focus back. */
  let changesNext: number | null = null;

  const people = $derived(peopleIn(detail));
  const strangers = $derived(detail.faces.filter((face) => typeof face.person !== "number"));

  /** "이 얼굴이 민준인가요?", about somebody put in by hand (PPL-11). */
  const question = $derived(detail.faceQuestion ?? null);
  const asked = $derived(people.find((person) => person.id === question?.person));
  /** It stays on screen until the photo was read again, and takes one answer. */
  const answers = new Answers<string>();
  const about = ({ face, person }: FaceQuestion) => `${face}:${person}`;
  const isOpen = $derived(!!shown && !!question && answers.isOpen(about(question), asOf));
  /** The face just answered about: its row keeps the focus when the question goes. */
  let left = $state.raw<{ face: FaceId; button: Element | null } | null>(null);
  async function answer(person: { name: string }, same: boolean) {
    if (!question || !isOpen) return;
    left = { face: question.face, button: document.activeElement };
    const done = await answers.give(
      about(question),
      change(commands.answerFaceQuestion(question, same), () =>
        same
          ? `이 얼굴을 ${given(person.name, "으로/로")} 정했어요`
          : `이 얼굴은 ${given(person.name, "이/가")} 아니라고 기억할게요`,
      ),
    );
    // The photo has changed meanwhile: show what there is now.
    if (!done) library.changed(false);
  }
  $effect(() => {
    if (left === null || (question?.face === left.face && !isOpen)) return;
    const { face, button } = left;
    left = null;
    // Only the focus that went with the buttons, not one the user has moved since.
    if (document.activeElement && document.activeElement !== document.body) return;
    const next = button?.isConnected
      ? button
      : section?.querySelector(`[data-face="${face}"] button`);
    if (next instanceof HTMLElement) next.focus();
  });

  async function addPerson(person: { id: PersonId; name: string }) {
    if (!shown) return;
    await change(
      commands.setPerson([shown.id], person.id, true),
      () => `이 사진에 ${given(person.name, "을/를")} 붙였어요`,
    );
  }

  async function replace(
    old: { id: PersonId; name: string; face: FaceId | null },
    person: { id: PersonId; name: string },
  ) {
    changing = null;
    if (!shown) return;
    if (old.face !== null) return nameFace(old.face, person);
    await change(
      commands.replacePerson([shown.id], old.id, person.id),
      () => `${given(old.name, "을/를")} ${given(person.name, "으로/로")} 바꿨어요`,
    );
  }

  async function confirmPerson(person: { id: PersonId; name: string }, right: boolean) {
    if (!shown) return;
    await change(
      commands.setPerson([shown.id], person.id, right),
      () => `${given(person.name, "이/가")} ${right ? "맞다고" : "아니라고"} 했어요`,
    );
  }

  async function removePerson(person: { id: PersonId; name: string }) {
    if (!shown) return;
    await change(
      commands.setPerson([shown.id], person.id, false),
      () => `이 사진에서 ${given(person.name, "을/를")} 뺐어요`,
    );
  }

  async function resetPerson(person: { id: PersonId; name: string }) {
    if (!shown) return;
    await change(
      commands.setPerson([shown.id], person.id, null),
      () => `${josa(person.name, "을/를")} AI 판단으로 되돌렸어요`,
    );
  }
</script>

<section bind:this={section}>
  <div class="heading">
    <h3>인물</h3>
    <PersonPicker onpick={addPerson} without={people.map((person) => person.id)}>
      {#snippet trigger(props)}
        <Button {...props} size="s" variant="ghost" icon={Plus}>인물 추가</Button>
      {/snippet}
    </PersonPicker>
  </div>
  {#each people as person (person.id)}
    <div
      class={["person", { near: person.face !== null && near === person.face }]}
      data-face={person.face}
      onpointerenter={() => (near = person.face)}
      onpointerleave={() => (near = null)}
      role="presentation"
    >
      <FaceImage face={person.face} />
      <b class="ellipsis">{person.name}</b>
      <StatusMark state={person.confirmed ? "human" : "auto"} />
      <!-- The picker opens where the menu was. -->
      <span class="more">
        <PersonPicker
          bind:open={() => changing === person.id, (next) => (changing = next ? person.id : null)}
          without={people.map((other) => other.id)}
          onpick={(next) => replace(person, next)}
        >
          {#snippet trigger(props)}
            <span {...props} class="anchor" tabindex="-1" aria-hidden="true"></span>
          {/snippet}
        </PersonPicker>
        <DropdownMenu.Root>
          <DropdownMenu.Trigger class="button ghost s icon-only" aria-label="{person.name} 더 보기">
            <Ellipsis size={16} strokeWidth={1.75} />
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content
              class="menu"
              sideOffset={4}
              align="end"
              onCloseAutoFocus={(event) => {
                if (changesNext === null) return;
                event.preventDefault();
                changing = changesNext;
                changesNext = null;
              }}
            >
              <DropdownMenu.Item class="menu-item" onSelect={() => (changesNext = person.id)}>
                다른 사람으로 바꾸기
              </DropdownMenu.Item>
              <DropdownMenu.Item class="menu-item" onSelect={() => removePerson(person)}>
                이 사진에서 빼기
              </DropdownMenu.Item>
              {#if person.confirmed}
                <DropdownMenu.Item class="menu-item" onSelect={() => resetPerson(person)}>
                  AI 판단으로 되돌리기
                </DropdownMenu.Item>
              {/if}
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      </span>
    </div>
  {/each}
  {#each detail.unsurePeople as person (person.id)}
    <div class="person">
      <FaceImage face={null} />
      <b class="ellipsis">아마 {person.name}</b>
      <StatusMark state="unsure" />
      <span class="confirm">
        <IconButton
          icon={Check}
          label="{josa(person.name, '이/가')} 맞아요"
          onclick={() => confirmPerson(person, true)}
        />
        <IconButton
          icon={X}
          label="{josa(person.name, '이/가')} 아니에요"
          onclick={() => confirmPerson(person, false)}
        />
      </span>
    </div>
  {/each}
  {#each strangers as face (face.id)}
    <div
      class={["person", { near: near === face.id }]}
      data-face={face.id}
      onpointerenter={() => (near = face.id)}
      onpointerleave={() => (near = null)}
      role="presentation"
    >
      <FaceImage face={face.id} />
      {#if question?.face === face.id && asked}
        <div class="question">
          <span>이 얼굴이 <b>{asked.name}</b>인가요?</span>
          <div>
            {#each [true, false] as same (same)}
              <Button size="s" disabled={!isOpen} onclick={() => answer(asked, same)}>
                {same ? "맞아요" : "다른 사람이에요"}
              </Button>
            {/each}
          </div>
        </div>
      {:else}
        <PersonPicker
          likely={detail.peopleWithoutFace}
          onpick={(person) => shown && nameFace(face.id, person)}
        >
          {#snippet trigger(props)}
            <LinkButton {...props}>누구인가요?</LinkButton>
          {/snippet}
        </PersonPicker>
      {/if}
    </div>
  {/each}
  {#if people.length + strangers.length + detail.unsurePeople.length === 0}
    <p class="meta">이 사진에서 찾은 사람이 없어요</p>
  {/if}
</section>

<style>
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    min-height: var(--h-s);
  }

  .person {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 48px;
    margin: 0 calc(-1 * var(--sp-2));
    padding: 0 var(--sp-2);
    border-radius: var(--r-m);
  }

  .person.near {
    background: var(--surface-2);
  }

  .person b {
    flex: 1;
  }

  .question {
    display: grid;
    gap: var(--sp-2);
    padding: var(--sp-2) 0;
  }

  .question b {
    font-weight: var(--fw-strong);
  }

  .question div {
    display: flex;
    gap: var(--sp-2);
  }

  .confirm {
    display: flex;
    gap: var(--sp-1);
  }

  .more {
    position: relative;
  }

  .anchor {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .more :global(.icon-only) {
    width: var(--h-s);
    padding: 0;
  }
</style>
