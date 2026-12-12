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
- 用 ＋ 選擇多張 PNG 或 APNG，填入系列與共用標籤。單檔上限 8 MiB，寬高各不超過 4096 像素。相同原檔只保留一份，重匯會略過，保留原本的分類。
- 游標移到貼圖上，點鉛筆可修改名稱、系列或標籤，點愛心可加入收藏。
- 用「所有系列」選擇 Group，或輸入「咖波 早安」找出同時符合兩個詞的貼圖。搜尋範圍受目前分頁和系列篩選限制。
- macOS 點貼圖會覆寫剪貼簿中的檔案參照，再自行切回聊天室按 ⌘ V。網頁預覽版點選會下載圖片。目標軟體的附件接受方式及動畫播放需個別測試。

## 本機資料

桌面版在 ~/Library/Application Support/app.animood.desktop/ 下保存 animood.sqlite3 與 stickers/ 原檔，備份時請一起保留。貼圖內容的 SHA-256 作為檔名及資料庫識別碼，名稱、系列與多個標籤分別由 stickers 和 sticker_tags 管理。收藏、最近使用和置頂偏好保存在 WebView 的 localStorage。瀏覽器預覽的貼圖使用 IndexedDB，與桌面版資料各自獨立。

## 驗證

```sh
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

內建 12 張原創透明動畫。若需重新產生，可安裝 Pillow 後執行 python3 scripts/moods.py。一般建置不需要 Python。

目前尚未實作拖曳輸出、自動貼上、完整貼圖包管理及 Windows 剪貼簿支援。
