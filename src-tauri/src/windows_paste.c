#define COBJMACROS
#define UNICODE
#include <windows.h>
#include <commctrl.h>
#include <initguid.h>
#include <uiautomation.h>

// Keep only a window handle and process ID, never titles or typed text.
typedef struct {
    HWND window;
    DWORD pid;
    DWORD generation;
} PasteTarget;

static SRWLOCK target_lock = SRWLOCK_INIT;
static PasteTarget last, pending;
static DWORD pending_sequence;
static BOOL installed, enabled;
static HWINEVENTHOOK foreground_hook;

static DWORD process_id(HWND window) {
    DWORD pid = 0;
    if (window) GetWindowThreadProcessId(window, &pid);
    return pid;
}

static void remember(HWND window) {
    if (!window) return;
    HWND root = GetAncestor(window, GA_ROOT);
    DWORD pid = process_id(root);
    if (!pid || pid == GetCurrentProcessId()) return;
    // Opening the notification area should not replace the user's last app.
    wchar_t name[64] = {0};
    GetClassNameW(root, name, ARRAYSIZE(name));
    if (!wcscmp(name, L"Shell_TrayWnd") || !wcscmp(name, L"Shell_SecondaryTrayWnd") ||
        !wcscmp(name, L"NotifyIconOverflowWindow") ||
        !wcscmp(name, L"TopLevelWindowForOverflowXamlIsland")) return;

    AcquireSRWLockExclusive(&target_lock);
    if (enabled && (last.window != root || last.pid != pid)) {
        last.window = root;
        last.pid = pid;
        ++last.generation;
    }
    ReleaseSRWLockExclusive(&target_lock);
}

void am_capture(void) {
    remember(GetForegroundWindow());
}

// Cross-process WM_ACTIVATE can arrive without the previous HWND. Observe
// foreground transitions instead, before the WebView takes focus.
static void CALLBACK foreground_changed(HWINEVENTHOOK hook, DWORD event, HWND window,
                                        LONG object, LONG child, DWORD thread, DWORD time) {
    (void)hook; (void)event; (void)object; (void)child; (void)thread; (void)time;
    if (window == GetForegroundWindow()) remember(window);
}

void am_resize_clip(HWND window);
void am_preserve_opacity(STYLESTRUCT *style);

static LRESULT CALLBACK picker_proc(HWND window, UINT msg, WPARAM wp, LPARAM lp,
                                    UINT_PTR id, DWORD_PTR data) {
    (void)data;
    if (msg == WM_STYLECHANGING && (int)wp == GWL_EXSTYLE && lp) {
        am_preserve_opacity((STYLESTRUCT *)lp);
    } else if (msg == WM_SIZE && wp != SIZE_MINIMIZED) {
        am_resize_clip(window);
    } else if (msg == WM_MOUSEACTIVATE) {
        am_capture();
    } else if (msg == WM_ACTIVATE && lp) {
        // Both activation and deactivation name the other window. A missing
        // handle or a transition inside Animood must not erase the last app.
        remember((HWND)lp);
    } else if (msg == WM_NCDESTROY) {
        if (foreground_hook) UnhookWinEvent(foreground_hook);
        foreground_hook = NULL;
        RemoveWindowSubclass(window, picker_proc, id);
    }
    return DefSubclassProc(window, msg, wp, lp);
}

void am_install(HWND window) {
    installed = SetWindowSubclass(window, picker_proc, 1, 0);
    if (installed) {
        foreground_hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND,
            NULL, foreground_changed, 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    }
}

int am_configure(int on) {
    if (!installed) return 0;
    AcquireSRWLockExclusive(&target_lock);
    enabled = on;
    if (!enabled) {
        last.window = NULL;
        last.pid = 0;
        ++last.generation;
        ZeroMemory(&pending, sizeof(pending));
        pending_sequence = 0;
    }
    ReleaseSRWLockExclusive(&target_lock);
    if (on) am_capture();
    return 1;
}

// Bind a copy to one destination. Later events may cancel but never redirect it.
void am_record_copy(DWORD sequence) {
    AcquireSRWLockExclusive(&target_lock);
    pending = last;
    pending_sequence = sequence;
    ReleaseSRWLockExclusive(&target_lock);
}

static BOOL still_current(PasteTarget saved) {
    AcquireSRWLockShared(&target_lock);
    BOOL current = enabled && saved.generation == last.generation;
    ReleaseSRWLockShared(&target_lock);
    return current;
}

// Use editability metadata only. Document controls can also be read-only pages.
static BOOL writable(IUIAutomationElement *field) {
    IUIAutomationValuePattern *value = NULL;
    if (SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_ValuePatternId,
            &IID_IUIAutomationValuePattern, (void **)&value)) && value) {
        BOOL read_only = TRUE;
        HRESULT hr = IUIAutomationValuePattern_get_CurrentIsReadOnly(value, &read_only);
        IUIAutomationValuePattern_Release(value);
        return SUCCEEDED(hr) && !read_only;
    }
    IUIAutomationTextPattern *text = NULL;
    if (FAILED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_TextPatternId,
            &IID_IUIAutomationTextPattern, (void **)&text)) || !text) return FALSE;
    IUIAutomationTextRange *range = NULL;
    BOOL editable = FALSE;
    if (SUCCEEDED(IUIAutomationTextPattern_get_DocumentRange(text, &range)) && range) {
        VARIANT attr;
        VariantInit(&attr);
        if (SUCCEEDED(IUIAutomationTextRange_GetAttributeValue(range, UIA_IsReadOnlyAttributeId, &attr)))
            editable = attr.vt == VT_BOOL && attr.boolVal == VARIANT_FALSE;
        VariantClear(&attr);
        IUIAutomationTextRange_Release(range);
    }
    IUIAutomationTextPattern_Release(text);
    return editable;
}

static BOOL editor_role(IUIAutomationElement *field, CONTROLTYPEID type) {
    if (type == UIA_EditControlTypeId || type == UIA_DocumentControlTypeId) return TRUE;
    // Some web-based editors expose only their ARIA textbox role.
    BSTR role = NULL;
    BOOL textbox = SUCCEEDED(IUIAutomationElement_get_CurrentAriaRole(field, &role)) &&
        role && !wcscmp(role, L"textbox");
    SysFreeString(role);
    return textbox;
}

static BOOL focused_editor(IUIAutomation *uia, DWORD pid) {
    IUIAutomationElement *field = NULL;
    if (FAILED(IUIAutomation_GetFocusedElement(uia, &field)) || !field) return FALSE;
    int app = 0;
    CONTROLTYPEID type = 0;
    BOOL password = TRUE, active = FALSE, focused = FALSE;
    BOOL ok = SUCCEEDED(IUIAutomationElement_get_CurrentProcessId(field, &app)) && (DWORD)app == pid &&
        SUCCEEDED(IUIAutomationElement_get_CurrentControlType(field, &type)) &&
        editor_role(field, type) &&
        SUCCEEDED(IUIAutomationElement_get_CurrentIsPassword(field, &password)) && !password &&
        SUCCEEDED(IUIAutomationElement_get_CurrentIsEnabled(field, &active)) && active &&
        writable(field) &&
        SUCCEEDED(IUIAutomationElement_get_CurrentHasKeyboardFocus(field, &focused)) && focused;
    IUIAutomationElement_Release(field);
    return ok;
}

static BOOL keys_released(void) {
    return !((GetAsyncKeyState(VK_CONTROL) | GetAsyncKeyState(VK_MENU) |
              GetAsyncKeyState(VK_SHIFT) | GetAsyncKeyState(VK_LWIN) |
              GetAsyncKeyState(VK_RWIN) | GetAsyncKeyState('V')) & 0x8000);
}

static int restore_and_paste(IUIAutomation *uia, HWND owner, PasteTarget saved, DWORD sequence) {
    HWND window = saved.window;
    HWND before = GetForegroundWindow();
    if (!still_current(saved) || (before != owner && before != window)) return 3;
    if (process_id(window) != saved.pid || !IsWindowVisible(window) || IsIconic(window)) return 6;
    if (GetClipboardSequenceNumber() != sequence) return 4;
    if (before != window && !SetForegroundWindow(window)) return 7;
    ULONGLONG deadline = GetTickCount64() + 1200;
    while (GetTickCount64() < deadline) {
        Sleep(35);
        HWND front = GetForegroundWindow();
        if (front == owner || !front) continue;
        if (front != window || !still_current(saved) || process_id(window) != saved.pid) return 3;
        if (!keys_released() || !focused_editor(uia, saved.pid)) continue;
        if (GetTickCount64() >= deadline || !still_current(saved) ||
            GetForegroundWindow() != window || !keys_released())
            return 3;
        if (GetClipboardSequenceNumber() != sequence) return 4;

        INPUT keys[4] = {0};
        for (int i = 0; i < 4; ++i) {
            keys[i].type = INPUT_KEYBOARD;
            keys[i].ki.wVk = (i == 0 || i == 3) ? VK_CONTROL : 'V';
            keys[i].ki.dwFlags = i >= 2 ? KEYEVENTF_KEYUP : 0;
        }
        return SendInput(4, keys, sizeof(INPUT)) == 4 ? 5 : 3;
    }
    return 2;
}

// Run UI Automation off the window thread. A clipboard write authorizes one paste.
int am_paste(HWND owner, DWORD sequence) {
    AcquireSRWLockExclusive(&target_lock);
    PasteTarget saved = pending;
    BOOL valid = sequence && pending_sequence == sequence;
    if (valid) pending_sequence = 0;
    ReleaseSRWLockExclusive(&target_lock);
    if (!valid || GetClipboardSequenceNumber() != sequence) return 4;
    if (!saved.window) return 6;
    if (FAILED(CoInitializeEx(NULL, COINIT_MULTITHREADED))) return 3;
    IUIAutomation *uia = NULL;
    int status = 3;
    if (SUCCEEDED(CoCreateInstance(&CLSID_CUIAutomation, NULL, CLSCTX_INPROC_SERVER,
                                   &IID_IUIAutomation, (void **)&uia))) {
        status = restore_and_paste(uia, owner, saved, sequence);
        IUIAutomation_Release(uia);
    }
    CoUninitialize();
    return status;
}
