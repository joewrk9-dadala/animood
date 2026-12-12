import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Zap,
  Settings,
  Clock3,
  Heart,
  Pin,
  Plus,
  Search,
  X,
  Copy,
  Layers,
  Pencil,
  Check,
} from "lucide-react";
import Editor, { type Draft } from "./Editor";
import {
  matches,
  saveMetadata,
  loadLibrary,
  importStickers,
  type Sticker,
} from "./library";
import { pasteMessage } from "./paste.ts";
import "@fontsource/fredoka/latin-600.css";
import "./App.css";
import Manager from "./Manager";
import { useLibraryList } from "./useLibraryList";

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
  const [items, save] = useState<Sticker[]>([]);
  const [pinned, pin] = useStored("pin", true);
  const [managing, manage] = useState(false);
  const stars = useLibraryList("stars");
  const history = useLibraryList("recent");
  const archive = useLibraryList("removed");
  const ready = stars.ready && history.ready && archive.ready;
  const favorites = stars.value;
  const recent = history.value;
  const all = items.filter((item) => !archive.value.includes(item.id));
  const [direct, setDirect] = useStored("directPaste", true);
  const [allowed, setAllowed] = useState(false);
  const [notice, notify] = useState(
    () => sessionStorage.getItem("restoreNotice") ?? "",
  );
  useEffect(() => {
    sessionStorage.removeItem("restoreNotice");
  }, []);
  const [busy, setBusy] = useState(false);
  async function configure(enabled: boolean, prompt = false) {
    if (!panel) return;
    try {
      setAllowed(await invoke<boolean>("configure_paste", { enabled, prompt }));
    } catch {
      setAllowed(false);
    }
  }
  useEffect(() => {
    const check = () => void configure(direct);
    check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, [direct]);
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
      const timer = setTimeout(() => notify(""), 5000);
      return () => clearTimeout(timer);
    }
  }, [notice]);
  useEffect(() => {
    panel?.setAlwaysOnTop(pinned).catch(() => notify("無法變更置頂狀態"));
  }, [pinned]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!managing && !draft && e.key === "Escape") {
        if (query) search("");
        else panel?.hide();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [query, draft, managing]);
  async function submit(pack: string, tags: string[], name: string) {
    if (!draft) return;
    setBusy(true);
    try {
      if (draft.item) {
        await saveMetadata([{ id: draft.item.id, name, pack, tags }]);
        notify("已更新貼圖");
      } else {
        const files = draft.files ?? [];
        const n = await importStickers(files, pack, tags, items);
        notify(
          n
            ? "已匯入 " + n + " 張，略過 " + (files.length - n) + " 張"
            : "請檢查重複檔案、已移除貼圖或圖片格式",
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
        const change = await invoke<number>("copy_sticker", { id: item.id });
        if (!direct) notify("已複製貼圖，請按 ⌘ V 貼上");
        else {
          const result = await invoke<number>("paste_original", {
            change,
          }).catch(() => 3);
          if (result === 1) setAllowed(false);
          notify(pasteMessage(result));
        }
      } else {
        const link = document.createElement("a");
        link.href = item.src;
        link.download = item.name + (item.gif ? ".gif" : ".png");
        link.click();
        notify("已要求下載原檔");
      }
      await history
        .write([item.id, ...recent.filter((id) => id !== item.id)].slice(0, 32))
        .catch(() => notify("無法儲存最近使用紀錄"));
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
  if (managing)
    return (
      <Manager
        items={items}
        removed={archive.value}
        setRemoved={archive.write}
        reload={() => refresh((r) => r + 1)}
        close={() => {
          choose("");
          search("");
          select("全部");
          manage(false);
        }}
      />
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
        <img className="brand" src="/animood.png" alt="" />
        <strong className="wordmark">Animood</strong>
        <button
          title="管理貼圖與設定"
          aria-label="管理貼圖與設定"
          disabled={!ready || busy}
          onClick={() => {
            notify("");
            manage(true);
          }}
        >
          <Settings size={18} />
        </button>
        {panel && (
          <>
            <button
              className={direct ? "active mode" : "mode"}
              disabled={busy}
              title={direct ? "切換為僅複製" : "直接插入會覆寫剪貼簿並嘗試貼上"}
              aria-pressed={direct}
              onClick={() => {
                notify("");
                setDirect(!direct);
              }}
            >
              {direct ? <Zap size={14} /> : <Copy size={14} />}
              {direct ? "直接插入" : "僅複製"}
            </button>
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
          accept=".png,.apng,.gif"
          onChange={(e) => {
            if (e.target.files?.length)
              edit({ files: Array.from(e.target.files) });
            e.target.value = "";
          }}
        />
        <button
          className="add"
          title="匯入 PNG、APNG 或 GIF"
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
                disabled={busy || !ready}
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
                disabled={busy || !ready}
                onClick={() =>
                  stars
                    .write(
                      liked
                        ? favorites.filter((id) => id !== item.id)
                        : [...favorites, item.id],
                    )
                    .catch(() => notify("無法儲存收藏"))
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
                ? "點右上角 ＋ 匯入 PNG、APNG 或 GIF"
                : tab === "最近"
                  ? "使用過的貼圖會出現在這裡"
                  : "點貼圖右上角的愛心加入收藏"}
          </p>
        )}
      </article>
      <footer role="status">
        {notice?.startsWith("已") ? (
          <Check size={15} />
        ) : direct && panel ? (
          <Zap size={15} />
        ) : (
          <Copy size={15} />
        )}
        {(stars.error || archive.error || history.error
          ? "無法載入貼圖紀錄，請重新啟動"
          : notice) ||
          (!panel ? (
            "網頁預覽 · 點選下載原檔"
          ) : !direct ? (
            "點選複製貼圖，再按 ⌘ V 貼上"
          ) : allowed ? (
            "點選貼回原輸入框 · 會覆寫剪貼簿"
          ) : (
            <>
              目前僅複製
              <button
                className="grant"
                onClick={() => void configure(true, true)}
              >
                啟用輔助使用
              </button>
            </>
          ))}
        {panel && !notice && <kbd>⌥ S</kbd>}
      </footer>
    </main>
  );
}
