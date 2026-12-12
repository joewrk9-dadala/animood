import { setMany, entries } from "idb-keyval";
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";

export type Metadata = {
  id: string;
  name: string;
  pack: string;
  tags: string[];
  gif?: boolean;
};
export type Sticker = Metadata & { src: string };

export function parseTags(text: string) {
  return [
    ...new Set(
      text
        .normalize("NFKC")
        .split(/[\s,、#]+/)
        .filter(Boolean),
    ),
  ];
}
export function matches(item: Metadata, text: string) {
  const haystack = [item.pack, item.name, ...item.tags]
    .join(" ")
    .normalize("NFKC")
    .toLowerCase();
  return parseTags(text.toLowerCase()).every((word) => haystack.includes(word));
}
export async function loadLibrary() {
  const all = new Map<string, Sticker>();
  const native = isTauri();
  const files = native ? [] : await entries<string, File | Metadata>();
  const rows = native
    ? await invoke<Metadata[]>("list_stickers")
    : files.flatMap(([, v]) => (v instanceof File ? [] : [v]));
  const dir = native ? await join(await appDataDir(), "stickers") : "";
  for (const [id, v] of files) {
    if (v instanceof File)
      all.set(id, {
        id,
        src: URL.createObjectURL(v),
        gif: v.type === "image/gif" || /\.gif$/i.test(v.name),
        name: v.name.replace(/\.(a?png|gif)$/i, ""),
        pack: "我的貼圖",
        tags: [],
      });
  }
  for (const data of rows) {
    const src =
      all.get(data.id)?.src ??
      (native
        ? convertFileSrc(dir + "/" + data.id + (data.gif ? ".gif" : ".png"))
        : null);
    if (src)
      all.set(data.id, {
        ...data,
        src,
        gif: all.get(data.id)?.gif ?? data.gif,
      });
  }
  return Array.from(all.values());
}

export async function saveMetadata(items: Metadata[]) {
  if (isTauri()) await invoke("save_stickers", { items });
  else await setMany(items.map((item) => ["meta:" + item.id, item]));
}
export async function importStickers(
  files: File[],
  pack: string,
  tags: string[],
  existing: Sticker[],
) {
  const accepted = new Map<string, File>();
  for (const file of files) {
    if (file.size > 8 * 1024 * 1024 || file.size < 14) continue;
    const bytes = await file.arrayBuffer();
    const header = new DataView(bytes);
    const gif =
      header.getUint32(0) === 0x47494638 &&
      [0x3961, 0x3761].includes(header.getUint16(4));
    if (gif) {
      if (header.getUint16(6, true) > 4096 || header.getUint16(8, true) > 4096)
        continue;
    } else if (
      file.size < 33 ||
      header.getUint32(0) !== 0x89504e47 ||
      header.getUint32(4) !== 0x0d0a1a0a ||
      header.getUint32(16) > 4096 ||
      header.getUint32(20) > 4096
    )
      continue;
    const img = new Image();
    img.src = URL.createObjectURL(file);
    try {
      await img.decode();
    } catch {
      continue;
    } finally {
      URL.revokeObjectURL(img.src);
    }
    const id = isTauri()
      ? await invoke<string>("import_sticker", new Uint8Array(bytes)).catch(
          () => "",
        )
      : Array.from(
          new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
          (n) => n.toString(16).padStart(2, "0"),
        ).join("");
    if (id && !existing.some((item) => item.id === id)) accepted.set(id, file);
  }
  if (!accepted.size) return 0;
  if (!isTauri()) await setMany([...accepted]);
  await saveMetadata(
    [...accepted].map(([id, file]) => ({
      id,
      name: file.name.replace(/\.(a?png|gif)$/i, "") || "貼圖",
      pack,
      tags,
    })),
  );
  return accepted.size;
}
