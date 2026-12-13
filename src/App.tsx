import { useEffect, useRef, useState } from "react";
import { delMany } from "idb-keyval";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Zap,
  Settings,
  Images,
  Minus,
  Clock3,
  Heart,
  Pin,
  FolderPlus,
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
import SettingsPage from "./Settings";
import { type Config, saveConfig } from "./config";
import FloatingIcon from "./FloatingIcon";
import { watchIdle } from "./idle";
import Manager from "./Manager";
import { useLibraryList } from "./useLibraryList";

const panel = isTauri() ? getCurrentWindow() : null;
const windows = !!panel && navigator.userAgent.includes("Windows");
document.documentElement.toggleAttribute("data-windows", windows);
const hideLabel = windows ? "縮到系統匣" : "縮到選單列";
const pasteKey = windows ? "Ctrl+V" : "⌘ V";
const tabs = [
  ["全部", Layers],
  ["最近", Clock3],
  ["收藏", Heart],
] as const;

export default function App({
  initial,
  loadError,
}: {
  initial: Config;
  loadError: string;
}) {
  const [config, setConfig] = useState(initial);
  const [configError, setConfigError] = useState(loadError);
  const {
    pin: pinned,
    theme,
    transparency,
    floating,
    idleSeconds: seconds,
    directPaste: direct,
  } = config;
  const writes = useRef(Promise.resolve());
  useEffect(() => {
    if (config === initial || loadError) return;
    // Serialize saves so rapid slider changes cannot finish out of order.
    writes.current = writes.current
      .then(() => saveConfig(config))
      .then(() => setConfigError(""))
      .catch((error) => setConfigError(`設定檔儲存失敗，${error}`));
  }, [config, initial, loadError]);
  const [tab, select] = useState<string>("全部");
  const [query, search] = useState("");
  const [draft, edit] = useState<Draft>();
  const [group, choose] = useState("");
  const [items, save] = useState<Sticker[]>([]);
  const [page, navigate] = useState<"picker" | "settings" | "manager">(
    "picker",
  );
  const [compact, collapse] = useState(false);
  const [autoHidden, setAutoHidden] = useState(false);
  const [choosingFiles, setChoosingFiles] = useState(false);
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    function update() {
      document.documentElement.dataset.theme =
        theme === "system" ? (media.matches ? "dark" : "light") : theme;
    }
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [theme]);
  const stars = useLibraryList("stars");
  const history = useLibraryList("recent");
  const archive = useLibraryList("removed");
  const ready = stars.ready && history.ready && archive.ready;
  const favorites = stars.value;
  const recent = history.value;
  const all = items.filter((item) => !archive.value.includes(item.id));
  const [allowed, setAllowed] = useState(false);
  const [notice, notify] = useState(
    () => sessionStorage.getItem("restoreNotice") ?? "",
  );
  useEffect(() => {
    sessionStorage.removeItem("restoreNotice");
  }, []);
  useEffect(() => {
    if (!panel) return;
    invoke("set_appearance", { transparency }).catch(() =>
      notify("無法套用視窗外觀"),
    );
  }, [transparency]);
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
  const [importing, setImporting] = useState(false);
  // CLI imports commit independently while the picker may be hidden.
  useEffect(() => {
    if (!panel) return;
    const reload = () => refresh((r) => r + 1);
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, []);
  async function importPacks() {
    setBusy(true);
    setImporting(true);
    notify("");
    try {
      const report = await invoke<{
        packs: number;
        added: number;
        skipped: number;
      } | null>("import_packs");
      if (!report) return;
      refresh((r) => r + 1);
      select("全部");
      choose("");
      search("");
      notify(
        `已處理 ${report.packs} 包，新增 ${report.added} 張，略過重複 ${report.skipped} 張`,
      );
    } catch (error) {
      notify("匯入失敗，" + String(error));
    } finally {
      setImporting(false);
      setBusy(false);
    }
  }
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
    if (!panel) return;
    panel
      .setAlwaysOnTop(pinned || compact)
      .catch(() => notify("無法變更置頂狀態"));
  }, [pinned, compact]);
  useEffect(() => {
    if (!panel) return;
    invoke("set_compact", { compact }).catch(() => {
      collapse(false);
      setConfig((current) => ({ ...current, floating: false }));
      notify("無法調整視窗大小");
    });
  }, [compact]);
  useEffect(() => {
    if (!panel) return;
    const listener = panel.listen("expand-picker", () => {
      collapse(false);
      window.dispatchEvent(new Event("activity"));
    });
    return () => {
      void listener.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    if (!panel) return;
    let disposed = false;
    const listener = panel.listen<{ hidden: boolean; compact: boolean }>(
      "fullscreen-visibility",
      ({ payload }) => {
        setAutoHidden(payload.hidden);
        collapse(payload.compact);
        if (!payload.hidden) window.dispatchEvent(new Event("activity"));
      },
    );
    listener
      .then(() => {
        if (!disposed)
          return invoke("watch_fullscreen", {
            enabled: config.autoHideFullscreen,
          });
      })
      .catch(() => notify("無法設定全螢幕偵測"));
    return () => {
      disposed = true;
      void listener.then((stop) => stop()).catch(() => {});
    };
  }, [config.autoHideFullscreen]);
  useEffect(() => {
    if (
      !panel ||
      autoHidden ||
      !floating ||
      compact ||
      page !== "picker" ||
      draft ||
      busy ||
      choosingFiles
    )
      return;
    return watchIdle(window, seconds, () => collapse(true));
  }, [
    autoHidden,
    floating,
    compact,
    page,
    draft,
    busy,
    seconds,
    choosingFiles,
  ]);
  useEffect(() => {
    const input = file.current;
    const cancel = () => setChoosingFiles(false);
    input?.addEventListener("cancel", cancel);
    return () => input?.removeEventListener("cancel", cancel);
  }, [page, compact]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (page === "picker" && !draft && !busy && e.key === "Escape") {
        if (compact) panel?.hide();
        else if (query) search("");
        else if (floating && panel) collapse(true);
        else panel?.hide();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [query, draft, page, busy, floating, compact]);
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
            : "請檢查檔案是否重複或圖片格式是否支援",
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
        if (!direct) notify(`已複製貼圖，請按 ${pasteKey} 貼上`);
        else {
          const result = await invoke<number>("paste_original", {
            change,
          }).catch(() => 3);
          if (result === 1) setAllowed(false);
          notify(pasteMessage(result, pasteKey));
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
  if (compact) return <FloatingIcon expand={() => collapse(false)} />;
  if (page === "settings")
    return (
      <SettingsPage
        config={config}
        error={configError}
        update={(patch) => setConfig((current) => ({ ...current, ...patch }))}
        close={() => navigate("picker")}
      />
    );
  if (page === "manager")
    return (
      <Manager
        items={all}
        onDelete={async (ids) => {
          const selected = new Set(ids);
          const keep = (id: string) => !selected.has(id);
          const complete = panel
            ? await invoke<boolean>("delete_stickers", { ids })
            : true;
          if (!panel) await delMany(ids.flatMap((id) => [id, "meta:" + id]));
          stars.sync(favorites.filter(keep));
          history.sync(recent.filter(keep));
          archive.sync(archive.value.filter(keep));
          save((current) => current.filter((item) => keep(item.id)));
          refresh((r) => r + 1);
          return complete;
        }}
        reload={() => refresh((r) => r + 1)}
        close={() => {
          choose("");
          search("");
          select("全部");
          navigate("picker");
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
          title="管理貼圖"
          aria-label="管理貼圖"
          disabled={!ready || busy}
          onClick={() => {
            notify("");
            navigate("manager");
          }}
        >
          <Images size={18} />
        </button>
        <button
          title="設定"
          aria-label="設定"
          disabled={busy}
          onClick={() => navigate("settings")}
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
                setConfig((c) => ({ ...c, directPaste: !c.directPaste }));
              }}
            >
              {direct ? <Zap size={14} /> : <Copy size={14} />}
              <span>{direct ? "直接插入" : "僅複製"}</span>
            </button>
            <button
              className={pinned ? "active" : ""}
              title={pinned ? "取消置頂" : "保持置頂"}
              aria-pressed={pinned}
              onClick={() => setConfig((c) => ({ ...c, pin: !c.pin }))}
            >
              <Pin size={17} />
            </button>
            <button
              title="縮成懸浮圖示"
              aria-label="縮成懸浮圖示"
              disabled={busy}
              onClick={() => collapse(true)}
            >
              <Minus size={18} />
            </button>
            <button
              title={hideLabel}
              aria-label={hideLabel}
              disabled={busy}
              onClick={() =>
                invoke("hide_panel").catch((err) => notify(String(err)))
              }
            >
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
            setChoosingFiles(false);
            if (e.target.files?.length)
              edit({ files: Array.from(e.target.files) });
            e.target.value = "";
          }}
        />
        {panel && (
          <button
            className="importPack"
            title="批次匯入貼圖包資料夾"
            aria-label="批次匯入貼圖包資料夾"
            disabled={busy || !ready}
            onClick={importPacks}
          >
            <FolderPlus size={17} />
            {importing ? "處理中" : "貼圖包"}
          </button>
        )}
        <button
          className="add"
          title="匯入 PNG、APNG 或 GIF"
          disabled={busy}
          onClick={() => {
            setChoosingFiles(true);
            file.current?.click();
          }}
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
      <footer role="status" title={notice || configError}>
        {notice?.startsWith("已") ? (
          <Check size={15} />
        ) : direct && panel ? (
          <Zap size={15} />
        ) : (
          <Copy size={15} />
        )}
        {(stars.error || archive.error || history.error
          ? "無法載入貼圖紀錄，請重新啟動"
          : importing
            ? "正在讀取貼圖包，請稍候…"
            : notice) ||
          (configError && "設定未儲存，請查看設定頁面") ||
          (!panel ? (
            "網頁預覽 · 點選下載原檔"
          ) : !direct ? (
            `點選複製貼圖，再按 ${pasteKey} 貼上`
          ) : allowed ? (
            "點選貼回原輸入框 · 會覆寫剪貼簿"
          ) : windows ? (
            "目前僅複製，請按 Ctrl+V 貼上"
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
        {panel && !notice && <kbd>{windows ? "Alt+S" : "⌥ S"}</kbd>}
      </footer>
    </main>
  );
}
