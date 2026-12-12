#import <AppKit/AppKit.h>

// Called from a blocking worker. Only a confirmed selection leaves AppKit.
char *am_choose_backup(void) {
    __block char *path = NULL;
    dispatch_sync(dispatch_get_main_queue(), ^{
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.canChooseFiles = NO;
        panel.canChooseDirectories = YES;
        panel.allowsMultipleSelection = NO;
        panel.level = NSModalPanelWindowLevel;
        panel.message = @"選擇含有 animood.sqlite3 和 stickers 的備份資料夾";
        panel.prompt = @"選擇備份";
        if ([panel runModal] != NSModalResponseOK) return;

        NSURL *folder = panel.URL;
        NSAlert *alert = [NSAlert new];
        alert.window.level = NSModalPanelWindowLevel;
        alert.messageText = @"要用這份備份取代目前的貼圖庫嗎？";
        alert.informativeText = [NSString stringWithFormat:
            @"%@\n\n貼圖、系列、標籤、收藏、最近使用和已移除紀錄都會被取代，不會合併。還原前會先將目前的貼圖庫備份到「下載項目」。", folder.path];
        [alert addButtonWithTitle:@"取消"];
        [alert addButtonWithTitle:@"取代並還原"];
        if ([alert runModal] == NSAlertSecondButtonReturn)
            path = strdup(folder.fileSystemRepresentation);
    });
    return path;
}

void am_free_path(char *path) { free(path); }
