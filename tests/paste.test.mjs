import assert from "node:assert/strict";
import test from "node:test";
import { pasteMessage } from "../src/paste.ts";

test("缺少權限、無輸入框或焦點改變時，提示手動貼上", () => {
  for (const code of [1, 2, 3]) {
    assert.match(pasteMessage(code), /已複製.*⌘ V/);
  }
});
test("剪貼簿後來被改寫時不引導使用者貼上其他內容", () => {
  assert.doesNotMatch(pasteMessage(4), /⌘ V/);
});
test("送出貼上指令後不聲稱目標已收到附件", () => {
  assert.match(pasteMessage(5), /已要求貼上/);
});

test("Windows 插入失敗或已要求貼上時顯示 Ctrl+V，剪貼簿改變時除外", () => {
  for (const code of [2, 3, 5, 6, 7]) {
    const message = pasteMessage(code, "Ctrl+V");
    assert.match(message, /Ctrl\+V/);
    assert.doesNotMatch(message, /⌘/);
  }
  assert.doesNotMatch(pasteMessage(4, "Ctrl+V"), /Ctrl\+V/);
});
