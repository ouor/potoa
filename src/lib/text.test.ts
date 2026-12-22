import { expect, test } from "vitest";
import { dateText, durationText, josa, readDate, shortPath } from "./text";

test("dates show only what is known", () => {
  expect(dateText("2023")).toBe("2023년");
  expect(dateText("2023-07")).toBe("2023년 7월");
  expect(dateText("2023-07-29")).toBe("2023년 7월 29일");
  expect(dateText("2023-07-29T14:14:05")).toBe("2023년 7월 29일 오후 2:14");
  expect(dateText("2023-07-29T00:05:00")).toBe("2023년 7월 29일 오전 12:05");
});

test("durations are rounded", () => {
  expect(durationText(40)).toBe("1분 안에");
  expect(durationText(700)).toBe("약 12분");
  expect(durationText(10_200)).toBe("약 2시간 50분");
  expect(durationText(7_190)).toBe("약 2시간");
});

test("particles follow the word", () => {
  expect(josa("2023년 7월", "으로/로")).toBe("2023년 7월로");
  expect(josa("바다", "이/가")).toBe("바다가");
  expect(josa("산", "이/가")).toBe("산이");
});

test("long paths keep both ends", () => {
  expect(shortPath("D:\\가족사진\\2023\\제주\\IMG_1.HEIC")).toBe("D:\\가족사진\\…\\IMG_1.HEIC");
  expect(shortPath("D:\\백업\\여름\\IMG_1.HEIC")).toBe("D:\\백업\\여름\\IMG_1.HEIC");
});

test("typed dates are read in the usual spellings", () => {
  expect(readDate("2023")).toBe("2023");
  expect(readDate("2023-7")).toBe("2023-07");
  expect(readDate("2023. 7. 1")).toBe("2023-07-01");
  expect(readDate("2023년 7월")).toBe("2023-07");
  for (const wrong of ["", "23-07", "2023-13", "2023-02-30", "2023-07-01-05", "7월"]) {
    expect(readDate(wrong)).toBeNull();
  }
});
