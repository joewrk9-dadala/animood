#import "../src-tauri/src/insert.m"
#include <assert.h>

static AMTarget *fixture(void) {
    AMTarget *t = [AMTarget new];
    t.app = NSRunningApplication.currentApplication;
    t.window = @1;
    t.field = @2;
    t.webArea = @3;
    t.page = @"https://example.org/chat/1";
    return t;
}

int main(void) {
    @autoreleasepool {
        assert(editable(@"AXTextArea", nil, YES));
        assert(editable(@"AXGroup", nil, YES));
        assert(!editable(@"AXTextField", @"AXSearchField", NO));
        assert(!editable(@"AXTextField", @"AXSecureTextField", NO));
        assert(!editable(@"AXButton", nil, NO));
        AMTarget *a = fixture(), *b = fixture();
        assert(same(a, b));
        assert(!same(a, nil));
        b.window = @4; assert(!same(a, b));
        b = fixture(); b.field = @4; assert(!same(a, b));
        b = fixture(); b.webArea = @4; assert(!same(a, b));
        b = fixture(); b.page = @"https://example.org/chat/2"; assert(!same(a, b));
    }
}
