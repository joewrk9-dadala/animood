# Animood

macOS 浮動貼圖面板，以 Tauri 2、React 和 TypeScript 開發。詳細規劃見 [PRD](PRD.md)。

## 開發

準備 Node.js 22.18 以上、Rust stable、Xcode Command Line Tools。SQLite 由 rusqlite 的 bundled 功能編入，使用者無需另裝資料庫。

```sh
npm ci
npm run build
npm run tauri dev
```

先建置前端，讓開發版複製範例時可從 dist 讀取原檔。若只需瀏覽器預覽，執行 npm run dev。兩種模式共用 1420 埠，請分開啟動。

## 操作

- ⌥ S 叫出面板，面板取得焦點時再按一次隱藏。圖釘切換置頂，拖曳標題移動。Esc 可清除搜尋或隱藏面板。從 Dock 也能重新開啟。
- 用 ＋ 選擇多張 PNG、APNG 或 GIF，填入系列與共用標籤。桌面版新匯入的 APNG 會轉成 GIF，只儲存轉檔結果，原始來源檔案不變。既有貼圖不會自動轉換。靜態 PNG 和 GIF 直接保留。瀏覽器預覽匯入不轉檔。GIF 的半透明邊緣會轉成透明或不透明，每幀最多 256 色。單檔及轉檔結果上限 8 MiB，APNG 最多 500 幀、合計 3200 萬像素，寬高各不超過 4096 像素。相同原檔只保留一份，重匯會略過，保留原本的分類。
- 游標移到貼圖上，點鉛筆可修改名稱、系列或標籤，點愛心可加入收藏。
- 用「所有系列」選擇 Group，或輸入「咖波 早安」找出同時符合兩個詞的貼圖。搜尋範圍受目前分頁和系列篩選限制。
- macOS 預設「直接插入」。首次點底部「啟用輔助使用」，到系統設定的「隱私權與安全性 → 輔助使用」允許 Animood。未授權時點選只會複製。點頂部模式按鈕可切換成「僅複製」。網頁預覽版點選會下載圖片。

## 直接插入測試

1. 在支援檔案貼上的 App 或網頁點選輸入框，例如 Chrome 內的 Discord 聊天欄。
2. 按 ⌥ S，選一張貼圖。面板也支援直接點擊置頂視窗。這種用法在滑鼠接近面板時會定期檢查前景焦點，移動過快可能只複製。
3. Animood 會覆寫系統剪貼簿，嘗試恢復原本的 App，核對視窗、焦點元件和可取得的網頁識別資料，再定向送出一次 ⌘ V。只在記憶體暫存目標，不讀取草稿文字，不會按 Enter。
4. 無法確認目標時會提示手動貼上。若貼上指令送出但 App 沒有加入附件，可直接按 ⌘ V。若剪貼簿在操作中被改寫，請重新選圖。系統無法確認對方是否接受附件或播放動畫，請先檢查草稿。

## 本機資料

桌面版在 ~/Library/Application Support/app.animood.desktop/ 下保存 animood.sqlite3 與 stickers/ 原檔，備份時請一起保留。貼圖內容的 SHA-256 作為檔名及資料庫識別碼，名稱、系列與多個標籤分別由 stickers 和 sticker_tags 管理。收藏、最近使用和置頂偏好保存在 WebView 的 localStorage。瀏覽器預覽的貼圖使用 IndexedDB，與桌面版資料各自獨立。

## 驗證

```sh
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

內建 12 張原創透明 GIF 動畫。若需重新產生，可安裝 Pillow 和 FFmpeg 後執行 python3 scripts/moods.py。一般建置不需要 Python。

目前尚未實作拖曳輸出、完整貼圖包管理及 Windows 剪貼簿支援。
