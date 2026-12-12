import assert from "node:assert/strict";
import test from "node:test";
import { matches, parseTags } from "../src/library.ts";

const sticker = {
  name: "打招呼",
  pack: "貓貓蟲咖波 × 初音未來",
  tags: ["早安", "Hello", "可愛"],
};
test("支援逗號、頓號、空白及 hashtag，合併重複標籤", () => {
  assert.deepEqual(parseTags(" #開心,早安、早安 可愛，謝謝 "), [
    "開心",
    "早安",
    "可愛",
    "謝謝",
  ]);
});
test("跨名稱、系列與標籤比對所有關鍵字", () => {
  assert.equal(matches(sticker, "咖波 #早安 招呼"), true);
  assert.equal(matches(sticker, "初音 #晚安"), false);
  assert.equal(matches(sticker, "ＨＥＬＬＯ"), true);
  assert.equal(matches(sticker, ""), true);
});
