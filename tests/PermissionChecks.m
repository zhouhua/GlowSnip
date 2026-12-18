// Replace system interactions before compiling the real capture and guide paths.
#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

static BOOL granted;
static NSURL *opened;
@interface FixtureWorkspace : NSObject
@property(class, readonly) FixtureWorkspace *sharedWorkspace;
@property(readonly) NSRunningApplication *frontmostApplication;
@end
@implementation FixtureWorkspace
+ (instancetype)sharedWorkspace {
    return [self new];
}
- (NSRunningApplication *)frontmostApplication {
    return nil;
}
- (BOOL)openURL:(NSURL *)url {
    opened = url;
    return YES;
}
- (void)activateFileViewerSelectingURLs:(NSArray *)urls {
    abort();
}
@end

#define CGPreflightScreenCaptureAccess() granted
#define CGRequestScreenCaptureAccess() (abort(), false)
#define CGEventCreate(source) (abort(), (CGEventRef)NULL)
#define NSWorkspace FixtureWorkspace
#import "../src-tauri/src/capture.m"
#import "../packages/permission-guide/native/PermissionGuide.m"

int main(void) {
    @autoreleasepool {
        [NSApplication.sharedApplication setActivationPolicy:NSApplicationActivationPolicyProhibited];
        NSCAssert(gs_capture(NULL, NULL) == 1, @"report permission before capturing");
        NSCAssert(!opened && !guide, @"capture itself must not open UI");
        NSCAssert(MPGOpenSettings(MPGScreenRecording) == MPGGuiding, @"start guidance");
        NSCAssert([opened.absoluteString hasSuffix:@"?Privacy_ScreenCapture"], @"recording pane");
        NSCAssert(guide.tile && guide.follow.valid && !guide.visible, @"offscreen drag guide ready");
        NSCAssert([AppURL().lastPathComponent isEqual:@"GlowSnip Fixture.app"], @"current bundle");
        granted = YES;
        [guide tick:guide.follow];
        NSCAssert(!guide && MPGReadStatus(MPGScreenRecording) == MPGGranted, @"dismiss after grant");
    }
    return 0;
}
