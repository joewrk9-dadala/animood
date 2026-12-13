import assert from "node:assert/strict";
import test from "node:test";
import { loadConfig, readLegacy, saveConfig } from "../src/config.ts";

test("移轉應用程式偏好，保留關閉選項，不含貼圖庫紀錄", () => {
  const saved = {
    theme: "dark",
    transparency: 65,
    pin: false,
    directPaste: false,
    floating: true,
    autoHideFullscreen: false,
    idleSeconds: 30,
  };
  const values = { ...saved, stars: ["id"], recent: ["id"] };
  assert.deepEqual(
    readLegacy({ getItem: (key) => JSON.stringify(values[key]) }),
    saved,
  );
});

test("個別損壞的舊設定使用預設值，不影響其他偏好", () => {
  const values = {
    pin: "false",
    transparency: "999",
    theme: "{",
    idleSeconds: "1",
  };
  assert.deepEqual(readLegacy({ getItem: (key) => values[key] ?? null }), {
    theme: "system",
    transparency: 0,
    pin: false,
    directPaste: true,
    floating: false,
    autoHideFullscreen: true,
    idleSeconds: 5,
  });
});

test("桌面版先查設定檔，只有缺少時才讀舊偏好，之後只寫回檔案", async (t) => {
  const original = ["window", "isTauri", "localStorage"].map((key) => [
    key,
    Object.getOwnPropertyDescriptor(globalThis, key),
  ]);
  t.after(() => {
    for (const [key, descriptor] of original) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor);
      else delete globalThis[key];
    }
  });
  const calls = [];
  let file = null;
  globalThis.isTauri = true;
  globalThis.window = {
    __TAURI_INTERNALS__: {
      invoke(command, args) {
        calls.push(command);
        if (command === "load_config") return file;
        assert.equal(command, "save_config");
        assert.equal(args.initialize, !file);
        file = args.config;
        return file;
      },
    },
  };
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key) => {
        calls.push(key);
        return key === "theme" ? '"dark"' : null;
      },
    },
  });
  const first = await loadConfig();
  assert.equal(first.error, "");
  assert.equal(first.config.theme, "dark");
  assert.equal(calls[0], "load_config");
  assert.equal(calls.at(-1), "save_config");
  calls.length = 0;
  await saveConfig({
    ...first.config,
    theme: "light",
    autoHideFullscreen: false,
  });
  const reloaded = await loadConfig();
  assert.equal(reloaded.config.theme, "light");
  assert.equal(reloaded.config.autoHideFullscreen, false);
  assert.deepEqual(calls, ["save_config", "load_config"]);
});
