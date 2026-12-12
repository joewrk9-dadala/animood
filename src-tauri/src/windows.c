#define COBJMACROS
#define UNICODE
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>

void am_record_copy(DWORD sequence);

// File drops preserve the original animation and PNG transparency.
DWORD am_copy_file(HWND owner, const wchar_t *path) {
    size_t bytes = (wcslen(path) + 1) * sizeof(wchar_t);
    HGLOBAL memory = GlobalAlloc(GHND, sizeof(DROPFILES) + bytes + sizeof(wchar_t));
    if (!memory) return 0;
    DROPFILES *drop = GlobalLock(memory);
    if (drop) {
        drop->pFiles = sizeof(DROPFILES);
        drop->fWide = TRUE;
        memcpy(drop + 1, path, bytes);
        GlobalUnlock(memory);
        if (OpenClipboard(owner)) {
            BOOL copied = EmptyClipboard() && SetClipboardData(CF_HDROP, memory);
            DWORD sequence = copied ? GetClipboardSequenceNumber() : 0;
            CloseClipboard();
            if (copied) {
                // The clipboard owns the buffer now.
                am_record_copy(sequence);
                return sequence;
            }
        }
    }
    GlobalFree(memory);
    return 0;
}

// Called on a blocking worker. The caller releases the selected path.
wchar_t *am_choose_folder(HWND owner, int importing) {
    if (FAILED(CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)))
        return NULL;
    IFileOpenDialog *dialog = NULL;
    wchar_t *path = NULL;
    if (SUCCEEDED(CoCreateInstance(&CLSID_FileOpenDialog, NULL, CLSCTX_INPROC_SERVER,
                                   &IID_IFileOpenDialog, (void **)&dialog))) {
        IShellItem *item = NULL;
        IFileOpenDialog_SetTitle(dialog, importing
            ? L"選擇含 manifest.json 的貼圖包，或含多個貼圖包的資料夾"
            : L"選擇含 animood.sqlite3 和 stickers 的備份資料夾");
        if (SUCCEEDED(IFileOpenDialog_SetOptions(dialog, FOS_PICKFOLDERS |
                FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR)) &&
            SUCCEEDED(IFileOpenDialog_Show(dialog, owner)) &&
            SUCCEEDED(IFileOpenDialog_GetResult(dialog, &item))) {
            IShellItem_GetDisplayName(item, SIGDN_FILESYSPATH, &path);
            IShellItem_Release(item);
        }
        IFileOpenDialog_Release(dialog);
    }
    CoUninitialize();
    if (path && !importing && MessageBoxW(owner,
            L"要用這份備份取代目前的貼圖庫嗎？\n\n貼圖、系列、標籤、收藏和最近使用紀錄都會被取代。還原前會先將目前的貼圖庫備份到下載資料夾。",
            L"還原貼圖庫", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES) {
        CoTaskMemFree(path);
        return NULL;
    }
    return path;
}

void am_free_path(wchar_t *path) { CoTaskMemFree(path); }

// The single picker keeps its alpha across changes to shadow and always-on-top.
static BYTE picker_alpha = 255;

void am_preserve_opacity(STYLESTRUCT *style) {
    // Tao rebuilds GWL_EXSTYLE from its own flags, which omit our layered bit.
    if (picker_alpha != 255) style->styleNew |= WS_EX_LAYERED;
}

static BOOL apply_opacity(HWND window) {
    LONG_PTR style = GetWindowLongPtrW(window, GWL_EXSTYLE);
    if (!(style & WS_EX_LAYERED)) {
        if (picker_alpha == 255) return TRUE;
        SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED);
    }
    return SetLayeredWindowAttributes(window, 0, picker_alpha, LWA_ALPHA);
}

int am_appearance(HWND window, unsigned char transparency) {
    picker_alpha = (BYTE)MulDiv(100 - min(transparency, 65), 255, 100);
    return apply_opacity(window);
}

// Match the clip to the actual pixel size, including per-monitor scaling.
static BOOL clipped;
static SIZE clip_size;

void am_resize_clip(HWND window) {
    RECT r;
    if (!clipped || !GetWindowRect(window, &r)) return;
    int width = r.right - r.left, height = r.bottom - r.top;
    if (clip_size.cx == width && clip_size.cy == height) return;
    clip_size.cx = width;
    clip_size.cy = height;
    int diameter = min(width, height) / 2;
    HRGN region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
    if (region && !SetWindowRgn(window, region, TRUE)) DeleteObject(region);
}

void am_clip_icon(HWND window, int compact) {
    clipped = compact;
    clip_size.cx = clip_size.cy = 0;
    if (compact) am_resize_clip(window);
    else SetWindowRgn(window, NULL, TRUE);
    apply_opacity(window);
}
