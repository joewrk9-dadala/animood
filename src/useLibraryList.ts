import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

export function useLibraryList(key: "stars" | "recent" | "removed") {
  const [value, set] = useState<string[]>([]);
  const [error, fail] = useState(false);
  const [ready, mark] = useState(false);
  useEffect(() => {
    let cancelled = false;
    async function init() {
      const legacy = JSON.parse(localStorage.getItem(key) ?? "[]");
      const ids = Array.isArray(legacy)
        ? legacy.filter((id) => typeof id === "string")
        : [];
      const stored = isTauri()
        ? await invoke<string[]>("library_state", {
            key,
            ids,
            initialize: true,
          })
        : ids;
      if (!cancelled) {
        set(stored);
        mark(true);
      }
    }
    init().catch(() => {
      if (!cancelled) fail(true);
    });
    return () => {
      cancelled = true;
    };
  }, [key]);
  async function write(ids: string[]) {
    if (!ready) throw new Error("尚未讀取貼圖紀錄");
    if (isTauri())
      await invoke("library_state", { key, ids, initialize: false });
    sync(ids);
  }
  function sync(ids: string[]) {
    if (!isTauri()) localStorage.setItem(key, JSON.stringify(ids));
    set(ids);
  }
  return { value, write, sync, ready, error };
}
