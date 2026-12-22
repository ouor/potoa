import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { say } from "$lib/app/toasts.svelte";
import InApp from "$lib/testing/InApp.svelte";
import { giveSize } from "$lib/testing/size";
import type { Component } from "svelte";
import GroupScreen from "./Group.svelte";

vi.mock("$lib/app/toasts.svelte", { spy: true });

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const rest = () => new Promise((done) => setTimeout(done, 200));

/** A name half typed for the first face of a group, which then goes elsewhere. */
async function type(goes: { person: number | null; cluster: number | null }) {
  giveSize();
  const overview = await commands.getPeople();
  const [group, other] = overview.status === "ok" ? overview.data.unnamed : [];
  if (!group || !other) throw new Error("no groups");
  const onleave = vi.fn();
  render(InApp, {
    of: GroupScreen as Component,
    group: { type: "cluster", id: group.id },
    onleave,
    onopen: () => {},
  });
  const field = await screen.findByLabelText<HTMLInputElement>("이름");
  await fireEvent.input(field, { target: { value: "새사람" } });
  await rest();

  const detail = await commands.getGroup({ type: "cluster", id: group.id });
  const others = await commands.getGroup({ type: "cluster", id: other.id });
  if (detail.status === "error" || others.status === "error") throw new Error("no faces");
  const [seen] = detail.data.faces;
  if (!seen) throw new Error("no face");
  // The number of the group goes on with faces of another group.
  const getGroup = vi
    .spyOn(commands, "getGroup")
    .mockImplementation(async ({ id }) => (id === group.id ? others : detail));
  const real = commands.getPhoto;
  vi.spyOn(commands, "getPhoto").mockImplementation(async (photo) => {
    const answer = await real(photo);
    if (answer.status === "error") return answer;
    const faces = answer.data.faces.map((each) =>
      each.id === seen.face ? { ...each, ...goes } : each,
    );
    return { ...answer, data: { ...answer.data, faces } };
  });
  library.changed(false);
  await rest();
  return { field, seen, getGroup, onleave };
}

test("a name being typed follows its face into another group", async () => {
  const { field, seen, getGroup, onleave } = await type({ person: null, cluster: 900 });
  await vi.waitFor(() => {
    expect(getGroup).toHaveBeenLastCalledWith({ type: "cluster", id: 900 });
  });
  await rest();
  expect(onleave).not.toHaveBeenCalled();
  expect(field.value).toBe("새사람");
  const name = vi.spyOn(commands, "nameGroup");
  await fireEvent.click(screen.getByRole("button", { name: "이름 붙이기" }));
  await vi.waitFor(() => expect(name.mock.lastCall?.[0].group.id).toBe(900));
  expect(name.mock.lastCall?.[0].faces).toContain(seen.face);
});

test("a name being typed goes when its face is somebody by now", async () => {
  const { onleave } = await type({ person: 1, cluster: null });
  await vi.waitFor(() => expect(onleave).toHaveBeenCalled());
  expect(vi.mocked(say).mock.lastCall?.[0]).toContain("적던 이름은 지웠어요");
});
