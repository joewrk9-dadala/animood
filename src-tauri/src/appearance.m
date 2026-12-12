#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

// Tauri invokes synchronous window commands on the main thread.
void am_appearance(void *handle, uint8_t transparency) {
    NSWindow *window = (__bridge NSWindow *)handle;
    NSView *content = window.contentView;
    if (window.opaque || content.layer.cornerRadius != 20) {
        window.opaque = NO;
        window.backgroundColor = NSColor.clearColor;
        content.wantsLayer = YES;
        content.layer.cornerRadius = 20;
        content.layer.masksToBounds = YES;
        window.hasShadow = YES;
        [window invalidateShadow];
    }
    window.alphaValue = 1.0 - MIN(transparency, 65) / 100.0;
}

// Keep the expanded size and constraints of the single picker window.
void am_compact(void *handle, int compact) {
    NSWindow *window = (__bridge NSWindow *)handle;
    static NSSize expanded, minimum, maximum;
    if ((expanded.width > 0) == !!compact) return;
    NSRect frame = window.frame;
    NSRect screen = (window.screen ?: NSScreen.mainScreen).visibleFrame;
    NSSize size;
    if (compact) {
        expanded = frame.size;
        minimum = window.minSize;
        maximum = window.maxSize;
        size = NSMakeSize(60, 60);
        window.minSize = size;
        window.maxSize = size;
    } else {
        size = expanded;
        expanded = NSZeroSize;
        window.maxSize = maximum;
        window.minSize = minimum;
    }
    // Anchor to the nearest edges, including on displays with negative origins.
    CGFloat x = NSMidX(frame) > NSMidX(screen) ? NSMaxX(frame) - size.width : NSMinX(frame);
    CGFloat y = NSMidY(frame) > NSMidY(screen) ? NSMaxY(frame) - size.height : NSMinY(frame);
    x = MAX(NSMinX(screen), MIN(x, NSMaxX(screen) - size.width));
    y = MAX(NSMinY(screen), MIN(y, NSMaxY(screen) - size.height));
    [window setFrame:NSMakeRect(x, y, size.width, size.height) display:YES];
    [window invalidateShadow];
}
