#define UNICODE
#include <windows.h>
#include <windowsx.h>
#include <commctrl.h>
#include <shellapi.h>

enum { SHOW_PICKER = 1, QUIT_APP = 2 };
static UINT tray_message, taskbar_created;
static BOOL installed, added;
static void (*tray_action)(int quit);

static NOTIFYICONDATAW tray_data(HWND window) {
    NOTIFYICONDATAW icon = {0};
    icon.cbSize = sizeof(icon);
    icon.hWnd = window;
    icon.uID = 1;
    return icon;
}

int am_tray_ready(HWND window) {
    if (!installed) return FALSE;
    NOTIFYICONDATAW icon = tray_data(window);
    icon.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    icon.uCallbackMessage = tray_message;
    // IDI_APPLICATION is the icon resource embedded in the executable by Tauri.
    icon.hIcon = LoadImageW(GetModuleHandleW(NULL), IDI_APPLICATION, IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
    if (!icon.hIcon) return FALSE;
    lstrcpyW(icon.szTip, L"Animood · 左鍵顯示，右鍵結束");
    if (added && Shell_NotifyIconW(NIM_MODIFY, &icon)) return TRUE;
    added = Shell_NotifyIconW(NIM_ADD, &icon);
    if (added) {
        icon.uVersion = NOTIFYICON_VERSION_4;
        if (!Shell_NotifyIconW(NIM_SETVERSION, &icon)) {
            Shell_NotifyIconW(NIM_DELETE, &icon);
            added = FALSE;
        }
    }
    return added;
}

void am_tray_balloon(HWND window) {
    NOTIFYICONDATAW icon = tray_data(window);
    icon.uFlags = NIF_INFO;
    icon.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
    lstrcpyW(icon.szInfoTitle, L"Animood 已縮到系統匣");
    lstrcpyW(icon.szInfo, L"點圖示或按 Alt+S 重新開啟。要完全關閉，請右鍵點圖示，選擇「結束 Animood」。");
    Shell_NotifyIconW(NIM_MODIFY, &icon);
}

static void show_menu(HWND window, POINT p) {
    HMENU menu = CreatePopupMenu();
    if (!menu) return;
    AppendMenuW(menu, MF_STRING, SHOW_PICKER, L"顯示 Animood\tAlt+S");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, QUIT_APP, L"結束 Animood");
    SetForegroundWindow(window);
    UINT command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                                 p.x, p.y, 0, window, NULL);
    DestroyMenu(menu);
    PostMessageW(window, WM_NULL, 0, 0);
    if (command == SHOW_PICKER || command == QUIT_APP) tray_action(command == QUIT_APP);
}

static LRESULT CALLBACK tray_proc(HWND window, UINT msg, WPARAM wp, LPARAM lp,
                                  UINT_PTR id, DWORD_PTR data) {
    (void)data;
    if (msg == tray_message && HIWORD(lp) == 1) {
        switch (LOWORD(lp)) {
            case NIN_SELECT:
            case NIN_KEYSELECT:
            case NIN_BALLOONUSERCLICK:
                tray_action(FALSE);
                break;
            case WM_CONTEXTMENU: {
                POINT p = {GET_X_LPARAM(wp), GET_Y_LPARAM(wp)};
                if (p.x == -1 && p.y == -1) GetCursorPos(&p);
                show_menu(window, p);
                break;
            }
        }
        return 0;
    }
    if (msg == taskbar_created) {
        // Explorer loses all notification area icons when it restarts.
        added = FALSE;
        if (!am_tray_ready(window) && !IsWindowVisible(window)) tray_action(FALSE);
    } else if (msg == WM_NCDESTROY) {
        NOTIFYICONDATAW icon = tray_data(window);
        if (added) Shell_NotifyIconW(NIM_DELETE, &icon);
        installed = added = FALSE;
        RemoveWindowSubclass(window, tray_proc, id);
    }
    return DefSubclassProc(window, msg, wp, lp);
}

void am_install_tray(HWND window, void (*action)(int)) {
    tray_action = action;
    tray_message = RegisterWindowMessageW(L"Animood.TrayIcon");
    taskbar_created = RegisterWindowMessageW(L"TaskbarCreated");
    installed = tray_message && taskbar_created && SetWindowSubclass(window, tray_proc, 2, 0);
    am_tray_ready(window);
}
