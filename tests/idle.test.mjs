import assert from "node:assert/strict";
import test from "node:test";
import { watchIdle } from "../src/idle.ts";

test("操作面板會重新倒數，閒置達設定秒數才收合", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const panel = new EventTarget();
  let count = 0;
  const stop = watchIdle(panel, 5, () => count++);
  for (const type of [
    "pointermove",
    "pointerdown",
    "wheel",
    "keydown",
    "focus",
    "activity",
  ]) {
    t.mock.timers.tick(4999);
    assert.equal(count, 0);
    panel.dispatchEvent(new Event(type));
  }
  t.mock.timers.tick(5000);
  assert.equal(count, 1);
  stop();
});

test("離開貼圖面板時取消倒數，返回後使用新秒數", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const panel = new EventTarget();
  let count = 0;
  const stop = watchIdle(panel, 3, () => count++);
  t.mock.timers.tick(2000);
  stop();
  panel.dispatchEvent(new Event("pointermove"));
  t.mock.timers.tick(60000);
  assert.equal(count, 0);
  const end = watchIdle(panel, 10, () => count++);
  t.mock.timers.tick(9999);
  assert.equal(count, 0);
  t.mock.timers.tick(1);
  assert.equal(count, 1);
  end();
});
