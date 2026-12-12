export function pasteMessage(status: number, key = "⌘ V") {
  switch (status) {
    case 1:
      return `缺少輔助使用權限，已複製，請按 ${key} 貼上`;
    case 2:
      return `找不到輸入框，已複製，請按 ${key} 貼上`;
    case 4:
      return "剪貼簿已被其他程式更新，請重新選圖";
    case 5:
      return `已要求貼上，若草稿沒出現圖片，請按 ${key}`;
    case 6:
      return `找不到原視窗，已複製，請按 ${key} 貼上`;
    case 7:
      return `無法切回原視窗，已複製，請按 ${key} 貼上`;
    case 8:
      return `無法確認能否編輯，已複製，請按 ${key} 貼上`;
    case 9:
      return "欄位受保護或唯讀，已複製，未自動貼上";
    case 10:
      return "無法確認焦點屬於原視窗，已複製，未自動貼上";
    case 11:
      return `焦點未被辨識為輸入框，已複製，請按 ${key} 貼上`;
    default:
      return `無法插入，已複製，請按 ${key} 貼上`;
  }
}
