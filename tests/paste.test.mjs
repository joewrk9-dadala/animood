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
  for (const code of [2, 3, 5, 6, 7, 8, 11]) {
    const message = pasteMessage(code, "Ctrl+V");
    assert.match(message, /Ctrl\+V/);
    assert.doesNotMatch(message, /⌘/);
  }
  assert.doesNotMatch(pasteMessage(4, "Ctrl+V"), /Ctrl\+V/);
});

test("Windows 會區分焦點、輸入框類型與編輯權限問題", () => {
  const message = (code) => pasteMessage(code, "Ctrl+V");
  assert.match(message(2), /找不到輸入框/);
  assert.match(message(8), /無法確認能否編輯/);
  assert.match(message(9), /受保護或唯讀/);
  assert.match(message(10), /焦點屬於原視窗/);
  assert.match(message(11), /未被辨識為輸入框/);
  for (const code of [9, 10]) {
    assert.doesNotMatch(message(code), /Ctrl\+V|已要求貼上/);
  }
});
