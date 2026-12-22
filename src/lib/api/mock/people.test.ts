import { expect, test } from "vitest";
import { commands, unwrap } from "$lib/api";

test("another name for a person is there at once, and undo takes it back", async () => {
  const [person] = (await unwrap(commands.getPeople())).people;
  if (!person) throw new Error("nobody");
  const nameOf = async () =>
    (await unwrap(commands.getGroup({ type: "person", id: person.id }))).name;
  await commands.nameGroup({ group: { type: "person", id: person.id }, faces: [] }, "새이름");
  expect(await nameOf()).toBe("새이름");
  await commands.undo(null);
  expect(await nameOf()).toBe(person.name);

  const id = await unwrap(commands.createPerson("민수"));
  expect((await unwrap(commands.getPeople())).people.map((each) => each.id)).toContain(id);
});
