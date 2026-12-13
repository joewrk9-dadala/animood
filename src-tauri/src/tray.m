#import <AppKit/AppKit.h>

// Keep the status item alive when the picker is ordered out.
@interface AMStatusMenu : NSObject
@property(strong) NSStatusItem *item;
@property(assign) void (*action)(int);
@end

@implementation AMStatusMenu
- (void)showPicker:(id)sender {
    self.action(0);
}
- (void)quit:(id)sender {
    self.action(1);
}
@end

static AMStatusMenu *menuTarget;
static NSTimer *watcher;

void am_install_tray(void *handle __unused, void (*action)(int)) {
    menuTarget = [AMStatusMenu new];
    menuTarget.action = action;
    menuTarget.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
    NSImage *icon = [NSApp.applicationIconImage copy];
    icon.size = NSMakeSize(19, 19);
    menuTarget.item.button.image = icon;
    menuTarget.item.button.toolTip = @"Animood";
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Animood"];
    [menu addItemWithTitle:@"顯示 Animood" action:@selector(showPicker:) keyEquivalent:@""].target = menuTarget;
    [menu addItem:NSMenuItem.separatorItem];
    [menu addItemWithTitle:@"結束 Animood" action:@selector(quit:) keyEquivalent:@""].target = menuTarget;
    menuTarget.item.menu = menu;
}

static BOOL isGame(NSRunningApplication *app) {
    static NSRunningApplication *cached;
    static BOOL game;
    if (![cached isEqual:app]) {
        cached = app;
        NSBundle *bundle = app.bundleURL ? [NSBundle bundleWithURL:app.bundleURL] : nil;
        NSString *category = [bundle objectForInfoDictionaryKey:@"LSApplicationCategoryType"];
        game = [category isKindOfClass:NSString.class] &&
            ([category isEqualToString:@"public.app-category.games"] || [category hasSuffix:@"-games"]);
    }
    return game;
}

static BOOL fullscreen(NSRunningApplication *app) {
    NSApplicationPresentationOptions options = NSApp.currentSystemPresentationOptions;
    if ((options & NSApplicationPresentationFullScreen) ||
        ((options & NSApplicationPresentationHideDock) &&
         (options & NSApplicationPresentationHideMenuBar))) return YES;

    // Borderless players can cover a display without entering a fullscreen Space.
    // Use window geometry only. No pixel capture or accessibility access needed.
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    for (NSDictionary *info in windows) {
        if ([info[(id)kCGWindowOwnerPID] intValue] != app.processIdentifier ||
            [info[(id)kCGWindowLayer] intValue] != 0) continue;
        CGRect bounds;
        if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds], &bounds))
            continue;
        for (NSScreen *screen in NSScreen.screens) {
            CGDirectDisplayID display = [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            if (CGRectContainsRect(bounds, CGRectInset(CGDisplayBounds(display), 1, 1))) return YES;
        }
        break;
    }
    return NO;
}

int am_watch_fullscreen(void *handle __unused, int enabled, void (*sample)(int)) {
    [watcher invalidate];
    watcher = nil;
    if (!enabled) return 1;
    watcher = [NSTimer scheduledTimerWithTimeInterval:0.6 repeats:YES block:^(NSTimer *timer __unused) {
        NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (!front) return;
        sample(front.processIdentifier != NSProcessInfo.processInfo.processIdentifier &&
               (isGame(front) || fullscreen(front)));
    }];
    watcher.tolerance = 0.1;
    return watcher != nil;
}

int am_auto_hide(void *handle, int hidden) {
    NSWindow *window = (__bridge NSWindow *)handle;
    if (hidden) {
        if (!menuTarget.item || !window.visible || window.miniaturized || window.attachedSheet) return 0;
        [window orderOut:nil];
    } else {
        [window orderFront:nil];
    }
    return window.visible != !!hidden;
}
