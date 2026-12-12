import { useEffect, useRef } from "react";
import { parseTags, type Sticker } from "./library";
export type Draft = { item?: Sticker; files?: File[] };
type Props = {
  draft: Draft;
  groups: string[];
  close: () => void;
  onSave: (pack: string, tags: string[], name: string) => Promise<void>;
  busy: boolean;
};
export default function Editor({ draft, groups, close, onSave, busy }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const { item, files } = draft;
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  return (
    <dialog
      ref={dialog}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          const data = new FormData(e.currentTarget);
          const pack = String(data.get("pack")).trim();
          const name = String(data.get("name") ?? "").trim();
          if (pack && (!item || name))
            void onSave(pack, parseTags(String(data.get("tags"))), name);
        }}
      >
        <h3>{item ? "編輯貼圖" : "匯入 " + files?.length + " 張貼圖"}</h3>
        {item && (
          <label>
            名稱
            <input
              name="name"
              required
              pattern=".*\S.*"
              defaultValue={item.name}
            />
          </label>
        )}
        <label>
          系列 Group
          <input
            name="pack"
            required
            pattern=".*\S.*"
            list="groups"
            defaultValue={item?.pack ?? "我的貼圖"}
            placeholder="貓貓蟲咖波 × 初音未來"
          />
        </label>
        <datalist id="groups">
          {groups.map((group) => (
            <option value={group} key={group} />
          ))}
        </datalist>
        <label>
          標籤
          <input
            name="tags"
            defaultValue={item?.tags.join("、")}
            placeholder="開心、早安、可愛"
          />
        </label>
        <small>用逗號或空格分隔{files ? "，套用至所有新貼圖" : ""}</small>
        <section>
          <button disabled={busy} type="button" onClick={close}>
            取消
          </button>
          <button disabled={busy} className="add" type="submit">
            {item ? "儲存" : "匯入"}
          </button>
        </section>
      </form>
    </dialog>
  );
}
