import { useState, useEffect, useRef } from "react";
import { ArrowLeft, Trash2, Check, Search, Pencil } from "lucide-react";
import { matches, parseTags, saveMetadata, type Sticker } from "./library";
import "./Manager.css";

type Props = {
  items: Sticker[];
  onDelete: (ids: string[]) => Promise<boolean>;
  reload: () => void;
  close: () => void;
};

export default function Manager({ items, onDelete, reload, close }: Props) {
  const [group, choose] = useState("");
  const [text, search] = useState("");
  const [selection, select] = useState<string[]>([]);
  const [dialog, show] = useState<"edit" | "delete" | null>(null);
  const [busy, wait] = useState(false);
  const [notice, tell] = useState("");
  const modal = useRef<HTMLDialogElement>(null);
  const groups = [...new Set(items.map((s) => s.pack))];
  const visible = items.filter(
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
  function confirmDelete() {
    const ids = picked.map((s) => s.id);
    void task(async () => {
      const complete = await onDelete(ids);
      show(null);
      clear();
      if (
        items
          .filter((item) => item.pack === group)
          .every((item) => ids.includes(item.id))
      )
        choose("");
      tell(
        complete
          ? "已永久刪除 " + ids.length + " 張貼圖"
          : "已刪除紀錄，但部分檔案未能清除",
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
        <small>貼圖庫 · {visible.length} 張</small>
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
          <p>{text || group ? "沒有符合的貼圖" : "貼圖庫是空的"}</p>
        )}
      </article>
      {notice && !dialog && (
        <div className="result" role="status">
          {notice}
        </div>
      )}
      <footer>
        <span>已選 {picked.length} 張</span>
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
        <button
          className="remove"
          disabled={!picked.length || busy}
          onClick={() => {
            tell("");
            show("delete");
          }}
        >
          <Trash2 size={15} />
          刪除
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
          {dialog === "delete" ? (
            <>
              <h3>
                永久刪除
                {single
                  ? "「" + single.name + "」"
                  : "這 " + picked.length + " 張貼圖"}
                ？
              </h3>
              <small>
                會從貼圖庫刪除所選貼圖、標籤、收藏及最近使用紀錄。此操作無法復原，原始匯入來源檔案不受影響。
              </small>
              {notice && (
                <div className="result" role="alert">
                  {notice}
                </div>
              )}
              <section>
                <button
                  disabled={busy}
                  onClick={() => {
                    show(null);
                    tell("");
                  }}
                >
                  取消
                </button>
                <button
                  className="remove"
                  disabled={busy}
                  onClick={confirmDelete}
                >
                  {busy ? "刪除中…" : "永久刪除"}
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
