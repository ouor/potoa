import { expect, test } from "vitest";
import type { Folder } from "$lib/api";
import { unreadableText } from "./folders";

const folder = (unreadableFolders: number, unreadableFiles: number) =>
  ({ unreadableFolders, unreadableFiles }) as Folder;

test("what could not be opened is counted over all folders", () => {
  expect(unreadableText([folder(0, 0)])).toBeNull();
  expect(unreadableText([folder(1, 0), folder(1, 3)])).toBe(
    "하위 폴더 2개와 사진 3장을 열지 못했어요",
  );
  expect(unreadableText([folder(2, 0)])).toBe("하위 폴더 2개를 열지 못했어요");
});
