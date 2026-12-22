import type { Group } from "$lib/api";

export const groupKey = (group: Group) => `${group.type}:${group.id}`;

/** Why a name cannot be used, before asking Rust. */
export function nameError(name: string): string | null {
  if (name.trim() === "") return "이름을 적어 주세요";
  if (name.trim().length > 20) return "20자까지 쓸 수 있어요";
  if (/[,;]/.test(name)) return "쉼표와 세미콜론은 쓸 수 없어요";
  return null;
}
