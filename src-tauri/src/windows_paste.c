#define COBJMACROS
#define UNICODE
#include <windows.h>
#include <commctrl.h>
#include <oleacc.h>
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

// Separate missing metadata from an explicit read-only or protected control.
enum EditorStatus {
    EDITABLE = 0, NO_FOCUS = 2, UNKNOWN_EDITOR = 8, PROTECTED_EDITOR = 9,
    OTHER_WINDOW = 10, NOT_EDITOR = 11
};

// Browser renderers can own the UIA element while the host owns the HWND.
// In that case require an ancestor belonging to the saved top-level window.
static BOOL belongs_to(IUIAutomation *uia, IUIAutomationElement *field, PasteTarget saved) {
    int pid = 0;
    if (SUCCEEDED(IUIAutomationElement_get_CurrentProcessId(field, &pid)) &&
        (DWORD)pid == saved.pid) return TRUE;
    IUIAutomationTreeWalker *walker = NULL;
    if (FAILED(IUIAutomation_get_RawViewWalker(uia, &walker)) || !walker) return FALSE;
    IUIAutomationElement *node = field;
    IUIAutomationElement_AddRef(node);
    BOOL found = FALSE;
    for (int i = 0; i < 32 && node; ++i) {
        UIA_HWND handle = NULL;
        if (SUCCEEDED(IUIAutomationElement_get_CurrentNativeWindowHandle(node, &handle)) && handle) {
            found = GetAncestor((HWND)handle, GA_ROOT) == saved.window;
            break;
        }
        IUIAutomationElement *parent = NULL;
        if (FAILED(IUIAutomationTreeWalker_GetParentElement(walker, node, &parent))) break;
        IUIAutomationElement_Release(node);
        node = parent;
    }
    if (node) IUIAutomationElement_Release(node);
    IUIAutomationTreeWalker_Release(walker);
    return found;
}

static int range_status(IUIAutomationTextRange *range) {
    VARIANT attr;
    VariantInit(&attr);
    int status = UNKNOWN_EDITOR;
    if (SUCCEEDED(IUIAutomationTextRange_GetAttributeValue(range, UIA_IsReadOnlyAttributeId, &attr))
            && attr.vt == VT_BOOL)
        status = attr.boolVal ? PROTECTED_EDITOR : EDITABLE;
    VariantClear(&attr);
    return status;
}

static int writable(IUIAutomationElement *field) {
    // Check the caret first. A whole document may mix editable and read-only regions.
    IUIAutomationTextPattern2 *caret = NULL;
    if (SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_TextPattern2Id,
            &IID_IUIAutomationTextPattern2, (void **)&caret)) && caret) {
        BOOL active = FALSE;
        IUIAutomationTextRange *range = NULL;
        int status = UNKNOWN_EDITOR;
        if (SUCCEEDED(IUIAutomationTextPattern2_GetCaretRange(caret, &active, &range)) && range) {
            if (active) status = range_status(range);
            IUIAutomationTextRange_Release(range);
        }
        IUIAutomationTextPattern2_Release(caret);
        if (status != UNKNOWN_EDITOR) return status;
    }
    IUIAutomationValuePattern *value = NULL;
    if (SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_ValuePatternId,
            &IID_IUIAutomationValuePattern, (void **)&value)) && value) {
        BOOL read_only = TRUE;
        HRESULT hr = IUIAutomationValuePattern_get_CurrentIsReadOnly(value, &read_only);
        IUIAutomationValuePattern_Release(value);
        if (SUCCEEDED(hr)) return read_only ? PROTECTED_EDITOR : EDITABLE;
    }
    IUIAutomationTextPattern *text = NULL;
    if (SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_TextPatternId,
            &IID_IUIAutomationTextPattern, (void **)&text)) && text) {
        IUIAutomationTextRange *range = NULL;
        int status = UNKNOWN_EDITOR;
        if (SUCCEEDED(IUIAutomationTextPattern_get_DocumentRange(text, &range)) && range) {
            status = range_status(range);
            IUIAutomationTextRange_Release(range);
        }
        IUIAutomationTextPattern_Release(text);
        if (status != UNKNOWN_EDITOR) return status;
    }
    // Some providers expose editability only through the legacy text role.
    IUIAutomationLegacyIAccessiblePattern *legacy = NULL;
    if (SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(field, UIA_LegacyIAccessiblePatternId,
            &IID_IUIAutomationLegacyIAccessiblePattern, (void **)&legacy)) && legacy) {
        DWORD state = 0, role = 0;
        BOOL known = SUCCEEDED(IUIAutomationLegacyIAccessiblePattern_get_CurrentRole(legacy, &role))
            && role == ROLE_SYSTEM_TEXT &&
            SUCCEEDED(IUIAutomationLegacyIAccessiblePattern_get_CurrentState(legacy, &state));
        IUIAutomationLegacyIAccessiblePattern_Release(legacy);
        if (known && (state & (STATE_SYSTEM_PROTECTED | STATE_SYSTEM_READONLY | STATE_SYSTEM_UNAVAILABLE)))
            return PROTECTED_EDITOR;
        if (known && (state & STATE_SYSTEM_FOCUSED)) return EDITABLE;
    }
    return UNKNOWN_EDITOR;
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

static int focused_editor(IUIAutomation *uia, PasteTarget saved) {
    IUIAutomationElement *field = NULL;
    if (FAILED(IUIAutomation_GetFocusedElement(uia, &field)) || !field) return NO_FOCUS;
    CONTROLTYPEID type = 0;
    BOOL password = TRUE, active = FALSE;
    int status;
    if (!belongs_to(uia, field, saved)) status = OTHER_WINDOW;
    else if (FAILED(IUIAutomationElement_get_CurrentIsPassword(field, &password)) ||
             FAILED(IUIAutomationElement_get_CurrentIsEnabled(field, &active))) status = UNKNOWN_EDITOR;
    else if (password || !active) status = PROTECTED_EDITOR;
    else if (FAILED(IUIAutomationElement_get_CurrentControlType(field, &type)) ||
             !editor_role(field, type)) status = NOT_EDITOR;
    else status = writable(field);

    // Some providers never report HasKeyboardFocus. Compare two focus snapshots
    // around the metadata queries so we also reject a mid-check focus change.
    if (status == EDITABLE) {
        IUIAutomationElement *now = NULL;
        BOOL same = FALSE;
        if (FAILED(IUIAutomation_GetFocusedElement(uia, &now)) || !now ||
            FAILED(IUIAutomation_CompareElements(uia, field, now, &same)) || !same)
            status = NO_FOCUS;
        if (now) IUIAutomationElement_Release(now);
    }
    IUIAutomationElement_Release(field);
    return status;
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
    int status = NO_FOCUS;
    ULONGLONG deadline = GetTickCount64() + 1600;
    while (GetTickCount64() < deadline) {
        Sleep(35);
        HWND front = GetForegroundWindow();
        if (front == owner || !front) continue;
        if (front != window || !still_current(saved) || process_id(window) != saved.pid) return 3;
        if (!keys_released()) continue;
        status = focused_editor(uia, saved);
        if (status != EDITABLE) continue;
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
    return GetClipboardSequenceNumber() == sequence ? status : 4;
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
