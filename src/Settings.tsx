import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  ArrowLeft,
  FolderOpen,
  HardDriveDownload,
  RotateCcw,
} from "lucide-react";
import { type Config, idleOptions } from "./config";
import "./Settings.css";

type Props = {
  config: Config;
  update: (patch: Partial<Config>) => void;
  error: string;
  close: () => void;
};

export default function Settings({ config, update, error, close }: Props) {
  const { theme, transparency, floating, idleSeconds: seconds } = config;
  const [busy, wait] = useState(false);
  const [notice, tell] = useState("");
  useEffect(() => {
    function escape(event: KeyboardEvent) {
      if (event.key === "Escape" && !busy) close();
    }
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [busy, close]);

  async function task(fn: () => Promise<void>) {
    wait(true);
    tell("處理中…");
    try {
      await fn();
    } catch (error) {
      tell("操作失敗，" + String(error));
    } finally {
      wait(false);
    }
  }

  function openFolder(imagesOnly: boolean) {
    void task(async () => {
      await invoke("open_library", { imagesOnly });
      tell("");
    });
  }

  return (
    <main className="settings">
      <header data-tauri-drag-region>
        <button disabled={busy} aria-label="返回貼圖面板" onClick={close}>
          <ArrowLeft size={20} />
        </button>
        <strong>設定</strong>
      </header>
      <div className="preferences">
        {error && <small role="alert">{error}</small>}
        <label>
          外觀
          <select
            value={theme}
            onChange={(e) =>
              update({ theme: e.target.value as Config["theme"] })
            }
          >
            <option value="system">跟隨系統</option>
            <option value="light">淺色</option>
            <option value="dark">深色</option>
          </select>
        </label>
        {isTauri() && (
          <>
            <label>
              視窗透明度
              <input
                type="range"
                min={0}
                max={65}
                value={transparency}
                aria-label="視窗透明度"
                aria-valuetext={transparency + "%"}
                onChange={(e) =>
                  update({ transparency: e.target.valueAsNumber })
                }
              />
              <output>{transparency}%</output>
            </label>
            <label>
              遊戲或全螢幕時自動隱藏
              <input
                type="checkbox"
                role="switch"
                checked={config.autoHideFullscreen}
                onChange={(e) =>
                  update({ autoHideFullscreen: e.target.checked })
                }
              />
            </label>
            <small>
              偵測到遊戲或全螢幕播放時，暫時隱藏面板和懸浮圖示。結束後恢復原狀。
            </small>
            <h3>懸浮圖示</h3>
            <label>
              閒置時縮成懸浮圖示
              <input
                type="checkbox"
                role="switch"
                checked={floating}
                onChange={(e) => update({ floating: e.target.checked })}
              />
            </label>
            <label>
              自動收合時間
              <select
                disabled={!floating}
                value={seconds}
                onChange={(e) =>
                  update({ idleSeconds: Number(e.target.value) })
                }
              >
                {idleOptions.map((n) => (
                  <option key={n} value={n}>
                    {n} 秒
                  </option>
                ))}
              </select>
            </label>
            <small>
              點一下圖示展開，拖曳可移動。設定、管理及編輯時會暫停收合。
            </small>
            <h3>資料夾與備份</h3>
            <fieldset disabled={busy}>
              <button onClick={() => openFolder(false)}>
                <FolderOpen size={16} />
                儲存資料夾
              </button>
              <button onClick={() => openFolder(true)}>
                <FolderOpen size={16} />
                匯入的圖片
              </button>
              <button
                onClick={() =>
                  task(async () => {
                    const name = await invoke<string>("backup_library");
                    tell("已備份到下載項目／" + name);
                  })
                }
              >
                <HardDriveDownload size={16} />
                建立備份
              </button>
              <button
                onClick={() =>
                  task(async () => {
                    const name = await invoke<string | null>("restore_library");
                    if (!name) return tell("");
                    sessionStorage.setItem(
                      "restoreNotice",
                      "已還原，原貼圖庫已備份到下載項目／" + name,
                    );
                    window.location.reload();
                  })
                }
              >
                <RotateCcw size={16} />
                從備份還原
              </button>
            </fieldset>
            <small role="status">
              {notice || "備份會存到「下載項目」，包含圖片、分類和使用紀錄。"}
            </small>
          </>
        )}
      </div>
    </main>
  );
}
