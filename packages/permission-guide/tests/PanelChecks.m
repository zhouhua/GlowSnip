// Offscreen AppKit fixture. Never opens Settings, changes permissions or initiates a real drag.
#import "../native/PermissionGuide.m"

int main(void) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyProhibited];
        NSCAssert([HostName() isEqualToString:@"Atlas Viewer"], @"use CFBundleDisplayName");
        NSCAssert([SettingsPane(MPGScreenRecording) isEqualToString:@"Privacy_ScreenCapture"],
                  @"recording pane");
        NSCAssert([SettingsPane(MPGAccessibility) isEqualToString:@"Privacy_Accessibility"],
                  @"accessibility pane");
        NSCAssert(MPGOpenSettings((MPGPermission)255) == MPGUnsupported, @"invalid pane");
        for (NSNumber *kind in @[ @(MPGScreenRecording), @(MPGAccessibility) ]) {
            MPGGuidePanel *panel = [[MPGGuidePanel alloc] initForPermission:kind.unsignedCharValue];
            NSCAssert(!panel.visible && panel.floatingPanel && !panel.hidesOnDeactivate,
                      @"nonactivating panel");
            NSCAssert([panel.title isEqualToString:@"Atlas Viewer"], @"host title");
            NSCAssert([panel.tile hitTest:NSMakePoint(58, 29)] == panel.tile, @"whole app tile must drag");
            NSDraggingItem *item = [panel.tile dragItem:AppURL() atPoint:NSMakePoint(3, 7)];
            NSPasteboardItem *payload = item.item;
            NSURL *url = [NSURL URLWithString:[payload stringForType:NSPasteboardTypeFileURL]];
            NSCAssert(url.isFileURL && [url.path hasSuffix:@"Fixture App.app"], @"offer this bundle only");
            NSCAssert([url.path isEqual:[payload stringForType:NSPasteboardTypeString]],
                      @"file URL and path agree");
            panel.follow = [NSTimer scheduledTimerWithTimeInterval:60
                                                            target:panel
                                                          selector:@selector(tick:)
                                                          userInfo:nil
                                                           repeats:YES];
            NSTimer *timer = panel.follow;
            [panel close];
            NSCAssert(!timer.valid && panel.follow == nil, @"timer must stop");
        }
    }
    return 0;
}
