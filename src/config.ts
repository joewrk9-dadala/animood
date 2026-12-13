import { invoke, isTauri } from "@tauri-apps/api/core";

export const idleOptions = [3, 5, 10, 15, 20, 30, 45, 60, 90, 120];

export type Config = {
  theme: "system" | "light" | "dark";
  transparency: number;
  pin: boolean;
  directPaste: boolean;
  floating: boolean;
  autoHideFullscreen: boolean;
  idleSeconds: number;
};

// Only app preferences migrate. Favorites and history belong to the library.
export function readLegacy(storage?: Pick<Storage, "getItem">): Config {
  function read(key: keyof Config): unknown {
    try {
      return JSON.parse(storage?.getItem(key) ?? "null");
    } catch {
      return null;
    }
  }

  const theme = read("theme");
  const transparency = read("transparency");
  const seconds = read("idleSeconds");
  return {
    theme: theme === "light" || theme === "dark" ? theme : "system",
    transparency:
      typeof transparency === "number" &&
      Number.isInteger(transparency) &&
      transparency >= 0 &&
      transparency <= 65
        ? transparency
        : 0,
    pin: read("pin") !== false,
    directPaste: read("directPaste") !== false,
    floating: read("floating") === true,
    autoHideFullscreen: read("autoHideFullscreen") !== false,
    idleSeconds:
      typeof seconds === "number" && idleOptions.includes(seconds)
        ? seconds
        : 5,
  };
}

export async function loadConfig() {
  try {
    if (!isTauri()) return { config: readLegacy(localStorage), error: "" };
    const saved = await invoke<Config | null>("load_config");
    if (saved) return { config: saved, error: "" };

    const config = await invoke<Config>("save_config", {
      config: readLegacy(localStorage),
      initialize: true,
    });
    return { config, error: "" };
  } catch (error) {
    // Do not replace an unreadable file with the defaults on startup.
    return {
      config: readLegacy(),
      error: `設定檔讀取失敗，本次變更不會儲存。${error}`,
    };
  }
}

export async function saveConfig(config: Config) {
  if (isTauri()) {
    await invoke("save_config", { config, initialize: false });
    return;
  }
  for (const [key, value] of Object.entries(config)) {
    localStorage.setItem(key, JSON.stringify(value));
  }
}
