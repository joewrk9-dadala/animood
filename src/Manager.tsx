import { useState, useEffect, useRef } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  ArrowLeft,
  FolderOpen,
  Archive,
  RotateCcw,
  Check,
  Search,
  HardDriveDownload,
  Pencil,
} from "lucide-react";
import { matches, parseTags, saveMetadata, type Sticker } from "./library";
import "./Manager.css";

type Props = {
  items: Sticker[];
  removed: string[];
  setRemoved: (ids: string[]) => Promise<void>;
  reload: () => void;
  close: () => void;
};

export default function Manager({
  items,
  removed,
  setRemoved,
  reload,
  close,
}: Props) {
  const [trash, viewTrash] = useState(false);
  const [group, choose] = useState("");
  const [text, search] = useState("");
  const [selection, select] = useState<string[]>([]);
  const [dialog, show] = useState<"storage" | "edit" | null>(null);
  const [busy, wait] = useState(false);
  const [notice, tell] = useState("");
  const modal = useRef<HTMLDialogElement>(null);
  const library = items.filter((s) => removed.includes(s.id) === trash);
  const groups = [...new Set(library.map((s) => s.pack))];
  const visible = library.filter(
    (s) => (!group || s.pack === group) && matches(s, text),
  );
  const picked = visible.filter((s) => selection.includes(s.id));
  const complete = !!picked.length && picked.length === visible.length;
  const single = picked.length === 1 ? picked[0] : undefined;
  useEffect(() => {
    if (dialog) modal.current?.showModal();
    const escape = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || busy || dialog) return;
      if (selection.length) select([]);
      else close();
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [dialog, busy, selection, close]);
  function clear() {
    select([]);
    tell("");
  }
  function reset() {
    clear();
    choose("");
    search("");
  }
  async function task(fn: () => Promise<void>) {
    wait(true);
    tell("");
    try {
      await fn();
    } catch (error) {
      tell("操作失敗，" + String(error));
    } finally {
      wait(false);
    }
  }
  function archive() {
    void task(async () => {
      const ids = picked.map((s) => s.id);
      await setRemoved(
        trash
          ? removed.filter((id) => !ids.includes(id))
          : [...removed, ...ids],
      );
      reset();
      tell(
        trash
          ? "已還原 " + ids.length + " 張"
          : "已移除 " + ids.length + " 張，可從「已移除」還原",
      );
    });
  }
  function update(data: FormData) {
    const pack = String(data.get("pack")).trim();
    const name = String(data.get("name") ?? "").trim();
    const tags = parseTags(String(data.get("tags")));
    const action = data.get("action");
    if (single && (!pack || !name)) {
      tell("請填寫名稱與系列");
      return;
    }
    if (!single && !pack && !tags.length) {
      tell("請輸入系列或標籤");
      return;
    }
    void task(async () => {
      await saveMetadata(
        picked.map((item) => ({
          id: item.id,
          name: name || item.name,
          pack: pack || item.pack,
          tags: single
            ? tags
            : action === "remove"
              ? item.tags.filter((tag) => !tags.includes(tag))
              : [...new Set([...item.tags, ...tags])],
        })),
      );
      show(null);
      reset();
      reload();
      tell("已更新 " + picked.length + " 張貼圖");
    });
  }
  return (
    <main className="manager">
      <header data-tauri-drag-region>
        <button disabled={busy} title="返回貼圖面板" onClick={close}>
          <ArrowLeft size={20} />
        </button>
        <strong>管理貼圖</strong>
        {isTauri() && (
          <button
            className="storage"
            disabled={busy}
            onClick={() => {
              tell("");
              show("storage");
            }}
          >
            <FolderOpen size={16} />
            資料夾與備份
          </button>
        )}
      </header>
      <section>
        <label>
          <Search size={16} />
          <input
            type="search"
            placeholder="搜尋貼圖、系列或標籤"
            value={text}
            onChange={(e) => {
              clear();
              search(e.target.value);
            }}
          />
        </label>
        <select
          aria-label="管理系列"
          value={group}
          onChange={(e) => {
            clear();
            choose(e.target.value);
          }}
        >
          <option value="">所有系列</option>
          {groups.map((g) => (
            <option key={g}>{g}</option>
          ))}
        </select>
      </section>
      <nav>
        <button
          aria-pressed={!trash}
          onClick={() => {
            reset();
            viewTrash(false);
          }}
        >
          貼圖庫{" "}
          {items.length -
            removed.filter((id) => items.some((s) => s.id === id)).length}
        </button>
        <button
          aria-pressed={trash}
          onClick={() => {
            reset();
            viewTrash(true);
          }}
        >
          已移除 {items.filter((s) => removed.includes(s.id)).length}
        </button>
        <button
          className="selectAll"
          disabled={!visible.length || busy}
          onClick={() => {
            tell("");
            select(complete ? [] : visible.map((s) => s.id));
          }}
        >
          {complete ? "取消全選" : "全選 " + visible.length + " 張"}
        </button>
      </nav>
      <article>
        {visible.map((item) => {
          const selected = selection.includes(item.id);
          return (
            <button
              key={item.id}
              className="row"
              disabled={busy}
              aria-pressed={selected}
              onClick={() => {
                tell("");
                select(
                  selected
                    ? selection.filter((id) => id !== item.id)
                    : [...selection, item.id],
                );
              }}
            >
              <img src={item.src} loading="lazy" alt="" />
              <span>
                <b>{item.name}</b>
                <small>
                  {[item.pack, ...item.tags.map((t) => "#" + t)].join("  ")}
                </small>
              </span>
              <i>{selected && <Check size={13} />}</i>
            </button>
          );
        })}
        {!visible.length && (
          <p>
            {text || group
              ? "沒有符合的貼圖"
              : trash
                ? "還沒有移除的貼圖"
                : "貼圖庫是空的"}
          </p>
        )}
      </article>
      {notice && !dialog && (
        <div className="result" role="status">
          {notice}
        </div>
      )}
      <footer>
        <span>已選 {picked.length} 張</span>
        {!trash && (
          <button
            disabled={!picked.length || busy}
            className="change"
            onClick={() => {
              tell("");
              show("edit");
            }}
          >
            <Pencil size={14} />
            {single ? "編輯" : "批次編輯"}
          </button>
        )}
        <button
          className={trash ? "change" : "remove"}
          disabled={!picked.length || busy}
          onClick={archive}
        >
          {trash ? (
            <>
              <RotateCcw size={15} />
              還原
            </>
          ) : (
            <>
              <Archive size={15} />
              移除
            </>
          )}
        </button>
      </footer>
      {dialog && (
        <dialog
          ref={modal}
          onCancel={(e) => {
            e.preventDefault();
            if (!busy) {
              show(null);
              tell("");
            }
          }}
        >
          {dialog === "storage" ? (
            <>
              <h3>資料夾與備份</h3>
              <button
                className="folder"
                disabled={busy}
                onClick={() =>
                  task(() => invoke("open_library", { imagesOnly: false }))
                }
              >
                <FolderOpen size={18} />
                開啟儲存資料夾
              </button>
              <button
                className="folder"
                disabled={busy}
                onClick={() =>
                  task(() => invoke("open_library", { imagesOnly: true }))
                }
              >
                <FolderOpen size={18} />
                只看匯入的圖片
              </button>
              <button
                className="folder"
                disabled={busy}
                onClick={() =>
                  task(async () => {
                    const name = await invoke<string | null>("restore_library");
                    if (!name) return;
                    sessionStorage.setItem(
                      "restoreNotice",
                      "還原完成，原貼圖庫已備份到下載項目／" + name,
                    );
                    window.location.reload();
                  })
                }
              >
                <RotateCcw size={18} />
                從備份還原
              </button>
              <small>
                備份會在「下載項目」建立新資料夾，包含圖片、系列、標籤、收藏、最近使用和已移除紀錄。
              </small>
              {notice && (
                <div role="status" className="result">
                  {notice}
                </div>
              )}
              <section>
                <button
                  disabled={busy}
                  onClick={() => {
                    tell("");
                    show(null);
                  }}
                >
                  關閉
                </button>
                <button
                  disabled={busy}
                  className="add"
                  onClick={() =>
                    task(async () => {
                      const name = await invoke<string>("backup_library");
                      tell("已備份到下載項目／" + name);
                    })
                  }
                >
                  <HardDriveDownload size={16} />
                  {busy ? "處理中…" : "建立備份"}
                </button>
              </section>
            </>
          ) : (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                update(new FormData(e.currentTarget));
              }}
            >
              <h3>編輯 {picked.length} 張貼圖</h3>
              {single && (
                <label>
                  名稱
                  <input required name="name" defaultValue={single.name} />
                </label>
              )}
              <label>
                系列
                <input
                  name="pack"
                  required={!!single}
                  list="series"
                  placeholder="留空保留各自的系列"
                  defaultValue={single?.pack}
                />
              </label>
              <datalist id="series">
                {groups.map((g) => (
                  <option key={g} value={g} />
                ))}
              </datalist>
              <label>
                {single ? (
                  "標籤"
                ) : (
                  <select name="action" aria-label="標籤操作">
                    <option value="add">新增標籤</option>
                    <option value="remove">移除標籤</option>
                  </select>
                )}
                <input
                  name="tags"
                  defaultValue={single?.tags.join("、")}
                  placeholder="開心、早安"
                />
              </label>
              <small>
                {single ? "用逗號或空格分隔標籤" : "未指定的標籤會保留"}
              </small>
              {notice && (
                <div role="status" className="result">
                  {notice}
                </div>
              )}
              <section>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    show(null);
                    tell("");
                  }}
                >
                  取消
                </button>
                <button className="add" disabled={busy}>
                  儲存
                </button>
              </section>
            </form>
          )}
        </dialog>
      )}
    </main>
  );
}
