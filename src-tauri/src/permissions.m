#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>

extern bool gs_chinese(void);

bool gs_granted(void) { return CGPreflightScreenCaptureAccess(); }

// Only the current signed application bundle can be offered to System Settings.
static NSURL *AppURL(void) {
    NSURL *url = NSBundle.mainBundle.bundleURL;
    return [url.pathExtension.lowercaseString isEqualToString:@"app"] ? url : nil;
}

@interface GSAppTile : NSView <NSDraggingSource>
@property(nonatomic) BOOL dragging;
@end

@implementation GSAppTile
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
    [item setDraggingFrame:NSMakeRect(p.x - 24, p.y - 24, 48, 48)
                  contents:NSApp.applicationIconImage];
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

@interface GSGuide : NSPanel
@property(nonatomic, strong) NSTimer *follow;
@property(nonatomic, strong) GSAppTile *tile;
@property(nonatomic) NSInteger ticks;
@property(nonatomic) BOOL seen;
@end

static GSGuide *guide;

static NSTextField *Label(NSString *s, CGFloat size, BOOL bold, NSRect rect) {
    NSTextField *label = [NSTextField labelWithString:s];
    label.font = [NSFont systemFontOfSize:size weight:bold ? NSFontWeightSemibold : NSFontWeightRegular];
    label.textColor = bold ? NSColor.labelColor : NSColor.secondaryLabelColor;
    label.frame = rect;
    return label;
}

@implementation GSGuide
- (instancetype)init {
    self = [super initWithContentRect:NSMakeRect(0, 0, 442, 88)
                            styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                              backing:NSBackingStoreBuffered
                                defer:NO];
    if (!self)
        return nil;
    self.title = @"GlowSnip";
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
    BOOL cn = gs_chinese();
    self.tile = [[GSAppTile alloc] initWithFrame:NSMakeRect(12, 12, 118, 64)];
    self.tile.wantsLayer = YES;
    self.tile.layer.cornerRadius = 10;
    self.tile.layer.backgroundColor = [NSColor colorWithSRGBRed:.388 green:.40 blue:.945 alpha:.15].CGColor;
    NSImageView *icon =
        [NSImageView imageViewWithImage:NSApp.applicationIconImage];
    icon.frame = NSMakeRect(5, 12, 40, 40);
    [self.tile addSubview:icon];
    [self.tile addSubview:Label(@"GlowSnip", 13, YES, NSMakeRect(46, 31, 72, 18))];
    [self.tile addSubview:Label(cn ? @"拖到列表" : @"Drag me", 11, NO, NSMakeRect(46, 15, 72, 16))];
    [bg addSubview:self.tile];
    [bg addSubview:Label(cn ? @"开启屏幕录制权限" : @"Allow screen recording", 14, YES,
                         NSMakeRect(143, 54, 246, 21))];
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
    if (++self.ticks > 360 || gs_granted()) {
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
        if (NSPointInRect(NSMakePoint(NSMidX(bounds), NSMidY(bounds)), candidate.frame))
            screen = candidate;
    }
    NSRect safe = NSInsetRect(screen.visibleFrame, 10, 10);
    CGFloat w = self.frame.size.width, h = self.frame.size.height;
    NSPoint pos;
    if (NSIsEmptyRect(bounds)) {
        if (self.seen || self.ticks < 4) {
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

bool gs_permission_guide(void) {
    NSURL *link = [NSURL
        URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"];
    if (![NSWorkspace.sharedWorkspace openURL:link])
        return false;
    [guide close];
    if (!AppURL()) {
        CGRequestScreenCaptureAccess();
        return true;
    }
    if (!gs_granted()) {
        guide = [GSGuide new];
        guide.follow = [NSTimer scheduledTimerWithTimeInterval:.45
                                                        target:guide
                                                      selector:@selector(tick:)
                                                      userInfo:nil
                                                       repeats:YES];
    }
    return true;
}
