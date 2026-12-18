#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>

#import "PermissionGuide.h"
#ifdef MPG_ACCESSIBILITY
#import <ApplicationServices/ApplicationServices.h>
#endif

static NSString *SettingsPane(MPGPermission kind) {
    switch (kind) {
    case MPGScreenRecording:
        return @"Privacy_ScreenCapture";
#ifdef MPG_ACCESSIBILITY
    case MPGAccessibility:
        return @"Privacy_Accessibility";
#endif
    }
    return nil;
}

static bool Granted(MPGPermission kind) {
    switch (kind) {
    case MPGScreenRecording:
        return CGPreflightScreenCaptureAccess();
#ifdef MPG_ACCESSIBILITY
    case MPGAccessibility:
        return AXIsProcessTrusted();
#endif
    }
    return false;
}

static NSString *Title(MPGPermission kind, BOOL cn) {
    switch (kind) {
    case MPGScreenRecording:
        return cn ? @"开启屏幕录制权限" : @"Allow screen recording";
#ifdef MPG_ACCESSIBILITY
    case MPGAccessibility:
        return cn ? @"开启辅助功能权限" : @"Allow accessibility access";
#endif
    }
    return nil;
}

static NSString *HostName(void) {
    NSBundle *host = NSBundle.mainBundle;
    for (NSString *key in @[ @"CFBundleDisplayName", @"CFBundleName" ]) {
        NSString *name = [host objectForInfoDictionaryKey:key];
        if (name.length)
            return name;
    }
    return NSProcessInfo.processInfo.processName;
}

// Only the current application bundle can be offered to System Settings.
static NSURL *AppURL(void) {
    NSURL *url = NSBundle.mainBundle.bundleURL;
    return [url.pathExtension.lowercaseString isEqualToString:@"app"] ? url : nil;
}

@interface MPGAppTile : NSView <NSDraggingSource>
@property(nonatomic) BOOL dragging;
@end

@implementation MPGAppTile
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    return YES;
}
- (NSView *)hitTest:(NSPoint)point {
    return [super hitTest:point] ? self : nil;
}
- (void)resetCursorRects {
    [self addCursorRect:self.bounds cursor:NSCursor.openHandCursor];
}
- (void)mouseDown:(NSEvent *)event {
    // Keep the mouse sequence on the tile so mouseDragged starts the file drag.
    self.dragging = NO;
}
- (void)mouseDragged:(NSEvent *)event {
    NSURL *url = AppURL();
    if (!url || self.dragging)
        return;
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    NSDraggingItem *item = [self dragItem:url atPoint:p];
    self.dragging = YES;
    [self beginDraggingSessionWithItems:@[ item ] event:event source:self];
}
- (NSDraggingItem *)dragItem:(NSURL *)url atPoint:(NSPoint)p {
    NSPasteboardItem *bundle = [NSPasteboardItem new];
    [bundle setString:url.absoluteString forType:NSPasteboardTypeFileURL];
    [bundle setString:url.path forType:NSPasteboardTypeString];
    NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:bundle];
    [item setDraggingFrame:NSMakeRect(p.x - 24, p.y - 24, 48, 48) contents:NSApp.applicationIconImage];
    return item;
}
- (NSDragOperation)draggingSession:(NSDraggingSession *)session
    sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    return NSDragOperationCopy;
}
- (void)draggingSession:(NSDraggingSession *)session
           endedAtPoint:(NSPoint)screenPoint
              operation:(NSDragOperation)operation {
    self.dragging = NO;
}
@end

@interface MPGGuidePanel : NSPanel
@property(nonatomic, strong) NSTimer *follow;
@property(nonatomic, strong) MPGAppTile *tile;
@property(nonatomic) MPGPermission permission;
@property(nonatomic) NSTimeInterval started;
- (instancetype)initForPermission:(MPGPermission)permission;
@property(nonatomic) BOOL seen;
@end

static MPGGuidePanel *guide;

static NSTextField *Label(NSString *s, CGFloat size, BOOL bold, NSRect rect) {
    NSTextField *label = [NSTextField labelWithString:s];
    label.font = [NSFont systemFontOfSize:size weight:bold ? NSFontWeightSemibold : NSFontWeightRegular];
    label.textColor = bold ? NSColor.labelColor : NSColor.secondaryLabelColor;
    label.frame = rect;
    return label;
}

@implementation MPGGuidePanel
- (instancetype)initForPermission:(MPGPermission)permission {
    self = [super initWithContentRect:NSMakeRect(0, 0, 442, 88)
                            styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                              backing:NSBackingStoreBuffered
                                defer:NO];
    if (!self)
        return nil;
    self.permission = permission;
    self.started = NSProcessInfo.processInfo.systemUptime;
    self.title = HostName();
    self.floatingPanel = YES;
    self.level = NSFloatingWindowLevel;
    self.hidesOnDeactivate = NO;
    self.releasedWhenClosed = NO;
    self.opaque = NO;
    self.backgroundColor = NSColor.clearColor;
    self.hasShadow = YES;
    self.movable = NO;
    self.collectionBehavior =
        NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    NSVisualEffectView *bg = [[NSVisualEffectView alloc] initWithFrame:self.contentView.bounds];
    bg.material = NSVisualEffectMaterialPopover;
    bg.state = NSVisualEffectStateActive;
    bg.wantsLayer = YES;
    bg.layer.cornerRadius = 15;
    bg.layer.masksToBounds = YES;
    self.contentView = bg;
    BOOL cn = [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"];
    self.tile = [[MPGAppTile alloc] initWithFrame:NSMakeRect(12, 12, 118, 64)];
    self.tile.wantsLayer = YES;
    self.tile.layer.cornerRadius = 10;
    self.tile.layer.backgroundColor = [NSColor colorWithSRGBRed:.388 green:.40 blue:.945 alpha:.15].CGColor;
    NSImageView *icon = [NSImageView imageViewWithImage:NSApp.applicationIconImage];
    icon.frame = NSMakeRect(5, 12, 40, 40);
    [self.tile addSubview:icon];
    NSTextField *name = Label(self.title, 13, YES, NSMakeRect(46, 31, 70, 18));
    name.lineBreakMode = NSLineBreakByTruncatingTail;
    self.tile.toolTip = self.title;
    [self.tile addSubview:name];
    [self.tile addSubview:Label(cn ? @"拖到列表" : @"Drag me", 11, NO, NSMakeRect(46, 15, 72, 16))];
    [bg addSubview:self.tile];
    [bg addSubview:Label(Title(permission, cn), 14, YES, NSMakeRect(143, 54, 246, 21))];
    [bg addSubview:Label(cn ? @"将左侧图标拖入列表，打开对应开关。"
                            : @"Drag the icon into the list and switch it on.",
                         12, NO, NSMakeRect(143, 34, 288, 18))];
    NSButton *finder = [NSButton buttonWithTitle:cn ? @"在访达中显示应用" : @"Reveal in Finder"
                                          target:self
                                          action:@selector(reveal:)];
    finder.bordered = NO;
    finder.contentTintColor = NSColor.controlAccentColor;
    finder.font = [NSFont systemFontOfSize:12];
    finder.alignment = NSTextAlignmentLeft;
    finder.frame = NSMakeRect(143, 10, 175, 21);
    [bg addSubview:finder];
    NSButton *close = [NSButton buttonWithImage:[NSImage imageWithSystemSymbolName:@"xmark.circle.fill"
                                                          accessibilityDescription:cn ? @"关闭" : @"Close"]
                                         target:self
                                         action:@selector(dismiss:)];
    close.bordered = NO;
    close.frame = NSMakeRect(409, 55, 24, 24);
    [bg addSubview:close];
    return self;
}
- (void)reveal:(id)sender {
    [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[ AppURL() ]];
}
- (void)dismiss:(id)sender {
    [self close];
}
- (void)close {
    [self.follow invalidate];
    self.follow = nil;
    [super close];
    if (guide == self)
        guide = nil;
}
- (void)tick:(NSTimer *)timer {
    if (self.tile.dragging)
        return;
    NSTimeInterval elapsed = NSProcessInfo.processInfo.systemUptime - self.started;
    if (elapsed >= 180 || Granted(self.permission)) {
        [self close];
        return;
    }
    NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
    if (![front.bundleIdentifier isEqualToString:@"com.apple.systempreferences"] &&
        ![front.bundleIdentifier isEqualToString:@"com.apple.SystemSettings"]) {
        [self orderOut:nil];
        return;
    }
    // CG window bounds are top-down, while AppKit is bottom-up. No accessibility permission needed.
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    NSRect bounds = NSZeroRect;
    for (NSDictionary *info in windows) {
        if ([info[(id)kCGWindowOwnerPID] intValue] != front.processIdentifier ||
            [info[(id)kCGWindowLayer] intValue] != 0)
            continue;
        CGRect frame;
        if (CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds],
                                                   &frame) &&
            frame.size.width > 490 && frame.size.height > 330) {
            bounds = NSMakeRect(frame.origin.x,
                                NSMaxY(NSScreen.screens.firstObject.frame) - CGRectGetMaxY(frame),
                                frame.size.width, frame.size.height);
            break;
        }
    }
    NSScreen *screen = NSScreen.mainScreen;
    for (NSScreen *candidate in NSScreen.screens) {
        if (!NSIsEmptyRect(bounds) &&
            NSPointInRect(NSMakePoint(NSMidX(bounds), NSMidY(bounds)), candidate.frame))
            screen = candidate;
    }
    NSRect safe = NSInsetRect(screen.visibleFrame, 10, 10);
    CGFloat w = self.frame.size.width, h = self.frame.size.height;
    NSPoint pos;
    if (NSIsEmptyRect(bounds)) {
        if (self.seen || elapsed < 1.8) {
            [self orderOut:nil];
            return;
        }
        pos = NSMakePoint(NSMidX(safe) - w / 2, NSMinY(safe) + 12);
    } else {
        self.seen = YES;
        CGFloat y = NSMinY(bounds) - h - 10;
        if (y < NSMinY(safe))
            y = NSMaxY(bounds) + h + 10 <= NSMaxY(safe) ? NSMaxY(bounds) + 10 : NSMinY(bounds) + 16;
        pos = NSMakePoint(NSMaxX(bounds) - w - 18, y);
    }
    pos.x = MAX(NSMinX(safe), MIN(pos.x, NSMaxX(safe) - w));
    pos.y = MAX(NSMinY(safe), MIN(pos.y, NSMaxY(safe) - h));
    [self setFrameOrigin:pos];
    if (!self.visible)
        [self orderFrontRegardless];
}
@end

MPGState MPGReadStatus(MPGPermission permission) {
    if (!NSThread.isMainThread)
        return MPGWrongThread;
    if (!SettingsPane(permission))
        return MPGUnsupported;
    if (Granted(permission))
        return MPGGranted;
    return guide && guide.permission == permission ? MPGGuiding : MPGRequired;
}

MPGState MPGOpenSettings(MPGPermission permission) {
    if (!NSThread.isMainThread)
        return MPGWrongThread;
    NSString *pane = SettingsPane(permission);
    if (!pane)
        return MPGUnsupported;
    NSString *link =
        [@"x-apple.systempreferences:com.apple.preference.security?" stringByAppendingString:pane];
    if (![NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:link]])
        return MPGOpenFailed;
    [guide close];
    if (Granted(permission))
        return MPGGranted;
    if (!AppURL()) {
        if (permission == MPGScreenRecording)
            CGRequestScreenCaptureAccess();
        return MPGReadStatus(permission);
    }
    guide = [[MPGGuidePanel alloc] initForPermission:permission];
    if (!guide)
        return MPGOpenFailed;
    guide.follow = [NSTimer scheduledTimerWithTimeInterval:.45
                                                    target:guide
                                                  selector:@selector(tick:)
                                                  userInfo:nil
                                                   repeats:YES];
    return MPGGuiding;
}

MPGState MPGDismiss(MPGPermission permission) {
    if (!NSThread.isMainThread)
        return MPGWrongThread;
    if (guide && guide.permission == permission)
        [guide close];
    return MPGReadStatus(permission);
}
