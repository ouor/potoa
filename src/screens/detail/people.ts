import { commands, type FaceId, type PersonId, type PhotoDetail } from "$lib/api";
import { change } from "$lib/app/changes";
import { josa } from "$lib/text";

/** Everyone in the photo, with the face that shows them. */
export const peopleIn = (detail: PhotoDetail | null) =>
  detail?.people.map((person) => ({
    ...person,
    face: detail.faces.find((face) => face.person === person.id)?.id ?? null,
  })) ?? [];

/** "‘지우’를" */
export const given = (name: string, particle: "이/가" | "을/를" | "으로/로") =>
  `‘${name}’${josa.pick(name, particle)}`;

export async function nameFace(face: FaceId, person: { id: PersonId; name: string }) {
  await change(
    commands.moveFaces([face], null, { type: "person", id: person.id }),
    () => `이 얼굴을 ${given(person.name, "으로/로")} 정했어요`,
  );
}
