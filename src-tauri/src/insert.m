#include <unistd.h>
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

// All focus state stays on the main thread. Never query AXValue or selected text.
@interface AMTarget : NSObject
@property(strong) NSRunningApplication *app;
@property(strong) id window;
@property(strong) id field;
@property(strong) id webArea;
@property(copy) NSString *page;
@end
@implementation AMTarget
@end

static AMTarget *target;
static BOOL enabled, installed, restoring;
static NSUInteger generation;

static id attribute(id element, NSString *name) {
    CFTypeRef value = NULL;
    if (!element || AXUIElementCopyAttributeValue((__bridge AXUIElementRef)element,
        (__bridge CFStringRef)name, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}

static BOOL editable(NSString *role, NSString *subrole, BOOL contentEditable) {
    if ([subrole isEqual:@"AXSecureTextField"] || [subrole isEqual:@"AXSearchField"]) return NO;
    return [role isEqual:@"AXTextArea"] || [role isEqual:@"AXTextField"] ||
        ([role isEqual:@"AXGroup"] && contentEditable);
}

static AMTarget *snapshot(NSRunningApplication *app) {
    if (!app || app.terminated || app.processIdentifier == getpid() || !AXIsProcessTrusted()) return nil;
    id ax = CFBridgingRelease(AXUIElementCreateApplication(app.processIdentifier));
    AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)ax, 0.12);
    // Some web engines expose focus only after an accessibility client connects.
    NSNumber *enhanced = attribute(ax, @"AXEnhancedUserInterface");
    if (enhanced && !enhanced.boolValue) {
        AXUIElementSetAttributeValue((__bridge AXUIElementRef)ax,
            CFSTR("AXEnhancedUserInterface"), kCFBooleanTrue);
    }
    id field = attribute(ax, @"AXFocusedUIElement");
    if (!field || !editable(attribute(field,@"AXRole"), attribute(field,@"AXSubrole"),
        [attribute(field,@"AXContentEditable") boolValue])) return nil;
    NSNumber *active = attribute(field,@"AXEnabled");
    if (active && !active.boolValue) return nil;
    id window = attribute(ax,@"AXFocusedWindow");
    if (!window) return nil;
    AMTarget *result = [AMTarget new];
    result.app = app;
    result.field = field;
    result.window = window;
    id node = field;
    for (int i=0; i<64 && node; i++) {
        NSString *role = attribute(node,@"AXRole");
        if ([role isEqual:@"AXToolbar"] || [role isEqual:@"AXComboBox"]) return nil;
        if ([role isEqual:@"AXWebArea"]) {
            result.webArea = node;
            result.page = [attribute(node,@"AXURL") description];
            break;
        }
        if ([role isEqual:@"AXWindow"]) break;
        node = attribute(node,@"AXParent");
    }
    return result;
}

static BOOL same(AMTarget *a, AMTarget *b) {
    return a && b && a.app.processIdentifier == b.app.processIdentifier &&
        [a.window isEqual:b.window] && [a.field isEqual:b.field] &&
        (a.webArea == b.webArea || [a.webArea isEqual:b.webArea]) &&
        (a.page == b.page || [a.page isEqual:b.page]);
}

static NSRunningApplication *front(void) {
    return NSWorkspace.sharedWorkspace.frontmostApplication;
}

void am_capture(void) {
    if (!NSThread.isMainThread) { dispatch_sync(dispatch_get_main_queue(), ^{ am_capture(); }); return; }
    if (!enabled || restoring) return;
    NSRunningApplication *app = front();
    if (app.processIdentifier != getpid()) {
        target = snapshot(app);
        if (target && front().processIdentifier != app.processIdentifier) target = nil;
    }
}

void am_enable(int on) {
    if (!NSThread.isMainThread) { dispatch_sync(dispatch_get_main_queue(), ^{ am_enable(on); }); return; }
    enabled = on;
    if (!enabled) { target = nil; generation++; }
    if (installed) return;
    installed = YES;
    [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceDidActivateApplicationNotification
        object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
        NSRunningApplication *app = note.userInfo[NSWorkspaceApplicationKey];
        if (app.processIdentifier == getpid()) return;
        if (restoring && app.processIdentifier == target.app.processIdentifier) return;
        generation++;
        target = nil;
    }];
    // A pinned panel can be clicked without using the global shortcut.
    [NSTimer scheduledTimerWithTimeInterval:0.4 repeats:YES block:^(NSTimer *timer __unused) {
        if (!enabled || restoring || NSApp.active || !AXIsProcessTrusted()) return;
        for (NSWindow *window in NSApp.windows) {
            if (window.visible && window.contentView && window.level >= NSNormalWindowLevel &&
                NSPointInRect(NSEvent.mouseLocation, NSInsetRect(window.frame,-100,-100))) {
                am_capture();
                break;
            }
        }
    }];
}

int am_access(int prompt) {
    return prompt ? AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)@{
        (__bridge NSString *)kAXTrustedCheckOptionPrompt:@YES}) : AXIsProcessTrusted();
}

// Called from a worker. Only the activation wait sleeps, never the UI thread.
int am_paste(long change) {
    __block AMTarget *saved = nil;
    __block NSUInteger token = 0;
    __block int status = 0;
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!AXIsProcessTrusted()) { status = 1; return; }
        if (!enabled || !target || restoring || target.app.terminated) { status = 2; return; }
        pid_t pid = front().processIdentifier;
        if (pid != getpid() && pid != target.app.processIdentifier) { status = 3; return; }
        saved = target;
        token = generation;
        restoring = YES;
        if (pid != saved.app.processIdentifier && ![saved.app activateWithOptions:0]) status = 3;
    });
    if (!saved) return status;
    for (int i=0; !status && i<20; i++) {
        usleep(30000);
        dispatch_sync(dispatch_get_main_queue(), ^{
            pid_t pid = front().processIdentifier;
            if (generation != token || !enabled || !AXIsProcessTrusted()) { status = 3; return; }
            if (pid == getpid()) return;
            if (pid != saved.app.processIdentifier) { status = 3; return; }
            AMTarget *now = snapshot(saved.app);
            if (!now) return;
            if (!same(saved,now) || front().processIdentifier != pid) { status = 3; return; }
            if (NSPasteboard.generalPasteboard.changeCount != change) { status = 4; return; }
            CGEventRef down = CGEventCreateKeyboardEvent(NULL,9,true);
            CGEventRef up = CGEventCreateKeyboardEvent(NULL,9,false);
            if (down && up) {
                CGEventSetFlags(down,kCGEventFlagMaskCommand);
                CGEventSetFlags(up,kCGEventFlagMaskCommand);
                CGEventPostToPid(pid,down);
                CGEventPostToPid(pid,up);
                status = 5;
            } else status = 3;
            if (down) CFRelease(down);
            if (up) CFRelease(up);
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{ restoring = NO; target = nil; });
    return status ?: 3;
}
