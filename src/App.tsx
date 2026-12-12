import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Clock3,
  Heart,
  Pin,
  Plus,
  Search,
  X,
  Copy,
  Smile,
  Layers,
  Pencil,
  Check,
} from "lucide-react";
import Editor, { type Draft } from "./Editor";
import {
  matches,
  saveMetadata,
  loadLibrary,
  importPng,
  type Sticker,
} from "./library";
import "./App.css";

const panel = isTauri() ? getCurrentWindow() : null;
const tabs = [
  ["全部", Layers],
  ["最近", Clock3],
  ["收藏", Heart],
] as const;
function useStored<T>(key: string, initial: T) {
  const [value, setValue] = useState<T>(
    () => JSON.parse(localStorage.getItem(key) ?? "null") ?? initial,
  );
  useEffect(
    () => localStorage.setItem(key, JSON.stringify(value)),
    [key, value],
  );
  return [value, setValue] as const;
}

export default function App() {
  const [tab, select] = useState<string>("全部");
  const [query, search] = useState("");
  const [draft, edit] = useState<Draft>();
  const [group, choose] = useState("");
  const [all, save] = useState<Sticker[]>([]);
  const [pinned, pin] = useStored("pin", true);
  const [favorites, favorite] = useStored<string[]>("stars", []);
  const [recent, remember] = useStored<string[]>("recent", []);
  const [notice, notify] = useState("");
  const [busy, setBusy] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const [revision, refresh] = useState(0);
  useEffect(() => {
    let disposed = false;
    let loaded: Sticker[] = [];
    loadLibrary()
      .then((items) => {
        if (disposed) items.forEach((item) => URL.revokeObjectURL(item.src));
        else {
          loaded = items;
          save(items);
        }
      })
      .catch(() => notify("無法讀取本機貼圖庫"));
    return () => {
      disposed = true;
      loaded.forEach((item) => URL.revokeObjectURL(item.src));
    };
  }, [revision]);
  useEffect(() => {
    if (notice) {
      const timer = setTimeout(() => notify(""), 3200);
      return () => clearTimeout(timer);
    }
  }, [notice]);
  useEffect(() => {
    panel?.setAlwaysOnTop(pinned).catch(() => notify("無法變更置頂狀態"));
  }, [pinned]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!draft && e.key === "Escape") {
        if (query) search("");
        else panel?.hide();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [query, draft]);
  async function submit(pack: string, tags: string[], name: string) {
    if (!draft) return;
    setBusy(true);
    try {
      if (draft.item) {
        await saveMetadata([{ id: draft.item.id, name, pack, tags }]);
        notify("已更新貼圖");
      } else {
        const files = draft.files ?? [];
        const n = await importPng(files, pack, tags, all);
        notify(
          n
            ? "已匯入 " + n + " 張，略過 " + (files.length - n) + " 張"
            : "沒有新增，請檢查重複檔案或圖片格式",
        );
        if (!n) return;
      }
      refresh((r) => r + 1);
      select("全部");
      choose(pack);
      search("");
    } catch {
      notify("儲存失敗，請檢查儲存空間");
    } finally {
      edit(undefined);
      setBusy(false);
    }
  }
  async function copy(item: Sticker) {
    setBusy(true);
    try {
      if (panel) {
        await invoke("copy_png", { id: item.id });
        notify("已複製原檔，請切回聊天室按 ⌘ V");
      } else {
        const link = document.createElement("a");
        link.href = item.src;
        link.download = item.name + ".png";
        link.click();
        notify("已要求下載原檔");
      }
      remember((prev) =>
        [item.id, ...prev.filter((id) => id !== item.id)].slice(0, 32),
      );
    } catch {
      notify("複製失敗，請重試");
    } finally {
      setBusy(false);
    }
  }
  const groups = [...new Set(all.map((s) => s.pack))];
  const term = query.trim();
  const base =
    tab === "最近"
      ? recent.flatMap((id) => all.filter((s) => s.id === id))
      : tab === "收藏"
        ? all.filter((s) => favorites.includes(s.id))
        : all;
  const shown = base.filter(
    (item) => (!group || item.pack === group) && matches(item, term),
  );
  return (
    <main>
      {draft && (
        <Editor
          draft={draft}
          groups={groups}
          close={() => edit(undefined)}
          busy={busy}
          onSave={submit}
        />
      )}
      <header data-tauri-drag-region>
        <span className="brand">
          <Smile size={21} />
        </span>
        <strong>Animood</strong>
        {panel && (
          <>
            <button
              className={pinned ? "active" : ""}
              title={pinned ? "取消置頂" : "保持置頂"}
              aria-pressed={pinned}
              onClick={() => pin(!pinned)}
            >
              <Pin size={17} />
            </button>
            <button title="隱藏面板" onClick={() => panel.hide()}>
              <X size={19} />
            </button>
          </>
        )}
      </header>
      <section>
        <label>
          <Search size={17} />
          <input
            type="search"
            placeholder="搜尋名稱、系列或標籤"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
        </label>
        <input
          hidden
          ref={file}
          type="file"
          multiple
          accept=".png,.apng"
          onChange={(e) => {
            if (e.target.files?.length)
              edit({ files: Array.from(e.target.files) });
            e.target.value = "";
          }}
        />
        <button
          className="add"
          title="匯入 PNG 或 APNG"
          disabled={busy}
          onClick={() => file.current?.click()}
        >
          <Plus size={22} />
        </button>
      </section>
      <nav>
        {tabs.map(([name, Icon]) => (
          <button
            aria-pressed={tab === name}
            key={name}
            onClick={() => {
              select(name);
              choose("");
              search("");
            }}
          >
            <Icon size={15} />
            {name}
          </button>
        ))}
        <select
          aria-label="系列 Group"
          value={group}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">所有系列</option>
          {groups.map((g) => (
            <option key={g} value={g}>
              {g}
            </option>
          ))}
        </select>
      </nav>
      <article key={tab + group}>
        {shown.map((item) => {
          const liked = favorites.includes(item.id);
          return (
            <div className="tile" key={item.id}>
              <button
                className="picture"
                title={[
                  item.name,
                  item.pack,
                  ...item.tags.map((t) => "#" + t),
                ].join(" · ")}
                disabled={busy}
                onClick={() => copy(item)}
              >
                <img
                  draggable={false}
                  src={item.src}
                  alt={item.name}
                  loading="lazy"
                />
              </button>
              <button
                className="edit"
                aria-label={"編輯 " + item.name}
                disabled={busy}
                onClick={() => edit({ item })}
              >
                <Pencil size={13} />
              </button>
              <button
                className="heart"
                aria-label={"收藏 " + item.name}
                aria-pressed={liked}
                onClick={() =>
                  favorite(
                    liked
                      ? favorites.filter((id) => id !== item.id)
                      : [...favorites, item.id],
                  )
                }
              >
                <Heart size={14} fill={liked ? "currentColor" : "none"} />
              </button>
            </div>
          );
        })}
        {!shown.length && (
          <p>
            {term || group
              ? "找不到符合的貼圖"
              : tab === "全部"
                ? "點右上角 ＋ 匯入 PNG 或 APNG"
                : tab === "最近"
                  ? "使用過的貼圖會出現在這裡"
                  : "點貼圖右上角的愛心加入收藏"}
          </p>
        )}
      </article>
      <footer role="status">
        {notice?.startsWith("已") ? <Check size={15} /> : <Copy size={15} />}
        {notice ||
          (panel ? "點選複製原檔，再按 ⌘ V 貼上" : "網頁預覽 · 點選下載原檔")}
        {panel && <kbd>⌥ S</kbd>}
      </footer>
    </main>
  );
}
