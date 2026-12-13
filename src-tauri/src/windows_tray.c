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

// Keep the picker out of the taskbar across hide/show and Tao style updates.
static LONG_PTR tray_style(LONG_PTR style) {
    return (style & ~WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
}

static LRESULT CALLBACK tray_proc(HWND window, UINT msg, WPARAM wp, LPARAM lp,
                                  UINT_PTR id, DWORD_PTR data) {
    (void)data;
    if (msg == WM_STYLECHANGING && (int)wp == GWL_EXSTYLE && lp) {
        STYLESTRUCT *style = (STYLESTRUCT *)lp;
        style->styleNew = (DWORD)tray_style(style->styleNew);
    }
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
    if (am_tray_ready(window)) {
        SetWindowLongPtrW(window, GWL_EXSTYLE, tray_style(GetWindowLongPtrW(window, GWL_EXSTYLE)));
    }
}

// The callback runs on the picker thread even while the WebView is hidden.
static UINT_PTR watch_timer;
static void (*fullscreen_sample)(int);

static BOOL covers_display(HWND front) {
    MONITORINFO monitor = {0};
    monitor.cbSize = sizeof(monitor);
    RECT client;
    if (!GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &monitor) ||
        !GetClientRect(front, &client)) return FALSE;
    POINT origin = {0};
    if (!ClientToScreen(front, &origin)) return FALSE;
    OffsetRect(&client, origin.x, origin.y);
    RECT screen = monitor.rcMonitor;
    // Compare the client area with the full monitor, not its work area.
    // Normal maximized windows still leave space for a caption or taskbar.
    if (IsZoomed(front) && (GetWindowLongW(front, GWL_STYLE) & WS_CAPTION)) return FALSE;
    return client.left <= screen.left + 1 && client.top <= screen.top + 1 &&
           client.right >= screen.right - 1 && client.bottom >= screen.bottom - 1;
}

static void CALLBACK check_fullscreen(HWND window, UINT msg, UINT_PTR id, DWORD time) {
    (void)msg; (void)time;
    if (id != watch_timer) return;
    HWND front = GetForegroundWindow();
    if (!front || IsIconic(front)) return;
    DWORD pid = 0;
    GetWindowThreadProcessId(front, &pid);
    if (!pid || pid == GetCurrentProcessId()) {
        if (front == window) fullscreen_sample(FALSE);
        return;
    }
    wchar_t name[128] = {0};
    GetClassNameW(front, name, ARRAYSIZE(name));
    if (front == GetDesktopWindow() || front == GetShellWindow() ||
        !wcscmp(name, L"WorkerW") || !wcscmp(name, L"Progman")) {
        fullscreen_sample(FALSE);
        return;
    }
    if (!wcscmp(name, L"Shell_TrayWnd") || !wcscmp(name, L"Shell_SecondaryTrayWnd") ||
        !wcscmp(name, L"NotifyIconOverflowWindow")) return;

    // Recognize common game windows even outside exclusive fullscreen.
    BOOL game = !wcscmp(name, L"UnityWndClass") || !wcscmp(name, L"UnrealWindow") ||
                !wcscmp(name, L"Valve001") || !wcscmp(name, L"LWJGL");
    QUERY_USER_NOTIFICATION_STATE state;
    BOOL exclusive = SUCCEEDED(SHQueryUserNotificationState(&state)) &&
                     state == QUNS_RUNNING_D3D_FULL_SCREEN;
    fullscreen_sample(game || exclusive || covers_display(front));
}

int am_watch_fullscreen(HWND window, int enabled, void (*sample)(int)) {
    if (watch_timer) KillTimer(window, watch_timer);
    fullscreen_sample = sample;
    watch_timer = enabled ? SetTimer(window, (UINT_PTR)&watch_timer, 600, check_fullscreen) : 0;
    return !enabled || watch_timer != 0;
}

int am_auto_hide(HWND window, int hidden) {
    if (hidden) {
        if (!IsWindowVisible(window) || !IsWindowEnabled(window) || IsIconic(window) ||
            !am_tray_ready(window)) return FALSE;
        ShowWindow(window, SW_HIDE);
    } else {
        ShowWindow(window, SW_SHOWNOACTIVATE);
    }
    return !!IsWindowVisible(window) != !!hidden;
}
