import {
  commands,
  type ClusterCard,
  type ClusterId,
  type FaceId,
  type Group,
  type PhotoId,
} from "$lib/api";

export const groupKey = (group: Group) => `${group.type}:${group.id}`;

/**
 * While faces are being found, groups without a name are made again, and one may hold other
 * faces than those on screen. A face stays itself: this is the group it is in now. `null`:
 * it has a name by now, or is gone.
 */
export async function groupOf(face: FaceId, photo: PhotoId): Promise<ClusterId | null> {
  const answer = await commands.getPhoto(photo);
  if (answer.status === "error") return null;
  const found = answer.data.faces.find(({ id }) => id === face);
  return typeof found?.person === "number" ? null : (found?.cluster ?? null);
}

type Cards = { unnamed: ClusterCard[]; hidden: ClusterCard[] };

/**
 * What to show when the groups have changed. While names are being typed (`held`), those
 * cards stay as they are and the others keep their order, so that no field moves, loses the
 * focus or stands below another face. New groups come last.
 */
export function settle(shown: Cards, now: Cards, held: ReadonlySet<ClusterId>): Cards {
  if (held.size === 0) return { unnamed: now.unnamed, hidden: now.hidden };
  const list = (before: ClusterCard[], after: ClusterCard[]) => {
    const fresh = new Map(after.map((card) => [card.id, card]));
    const kept = before.flatMap((card) =>
      held.has(card.id) ? [card] : (fresh.get(card.id) ?? []),
    );
    const known = new Set([...held, ...kept.map(({ id }) => id)]);
    return [...kept, ...after.filter(({ id }) => !known.has(id))];
  };
  return {
    unnamed: list(shown.unnamed, now.unnamed),
    hidden: list(shown.hidden, now.hidden),
  };
}

/** Why a name cannot be used, before asking Rust. */
export function nameError(name: string): string | null {
  if (name.trim() === "") return "이름을 적어 주세요";
  if (name.trim().length > 20) return "20자까지 쓸 수 있어요";
  if (/[,;]/.test(name)) return "쉼표와 세미콜론은 쓸 수 없어요";
  return null;
}
