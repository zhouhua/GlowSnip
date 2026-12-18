#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

typedef struct {
    uint32_t x, y, w, h;
} Region;
typedef void (*Receive)(void *, uint32_t, uint32_t, const uint8_t *, Region *, size_t, uint32_t);

// ScreenCaptureKit and Quartz use a top-left desktop origin. Intersect in
// points before scaling each edge to the corresponding display's real pixels.
static bool gs_window_region(CGRect rect, CGRect bounds, size_t w, size_t h, Region *out) {
    CGRect box = CGRectIntersection(rect, bounds);
    if (CGRectIsNull(box) || box.size.width < 12 || box.size.height < 12)
        return false;
    double sx = w / bounds.size.width, sy = h / bounds.size.height;
    uint32_t x = lround((box.origin.x - bounds.origin.x) * sx);
    uint32_t y = lround((box.origin.y - bounds.origin.y) * sy);
    uint32_t right = lround((CGRectGetMaxX(box) - bounds.origin.x) * sx);
    uint32_t bottom = lround((CGRectGetMaxY(box) - bounds.origin.y) * sy);
    *out = (Region){x, y, right - x, bottom - y};
    return true;
}

// Called by a Rust blocking worker. Completion blocks own their results, never the Rust context.
int gs_capture(void *context, Receive receive) {
    @autoreleasepool {
        // Let the launcher open the same draggable guide as the permission button.
        if (!CGPreflightScreenCaptureAccess())
            return 1;
        CGEventRef event = CGEventCreate(NULL);
        if (!event)
            return 2;
        CGPoint cursor = CGEventGetLocation(event);
        CFRelease(event);
        __block SCShareableContent *content;
        dispatch_semaphore_t contentReady = dispatch_semaphore_create(0);
        [SCShareableContent getShareableContentExcludingDesktopWindows:YES
                                                   onScreenWindowsOnly:YES
                                                     completionHandler:^(SCShareableContent *result,
                                                                         NSError *__unused error) {
                                                       content = result;
                                                       dispatch_semaphore_signal(contentReady);
                                                     }];
        if (dispatch_semaphore_wait(contentReady, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)))
            return 2;
        // Start every request before waiting. Only this worker calls Receive, even
        // if the deadline expires and ScreenCaptureKit finishes a request later.
        NSMutableArray<SCDisplay *> *screens = [NSMutableArray array];
        for (SCDisplay *d in content.displays) {
            if (CGDisplayMirrorsDisplay(d.displayID) != kCGNullDirectDisplay ||
                CGRectIsEmpty(d.frame))
                continue;
            if (CGRectContainsPoint(d.frame, cursor))
                [screens insertObject:d atIndex:0];
            else
                [screens addObject:d];
        }
        if (!screens.count)
            return 2;
        NSArray *info = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
        NSMutableDictionary<NSNumber *, id> *images = [NSMutableDictionary dictionary];
        dispatch_group_t pending = dispatch_group_create();
        for (SCDisplay *screen in screens) {
            SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:@[]];
            SCStreamConfiguration *config = [SCStreamConfiguration new];
            config.width = lround(screen.frame.size.width * filter.pointPixelScale);
            config.height = lround(screen.frame.size.height * filter.pointPixelScale);
            if (!config.width || !config.height || config.width > 64000000 / config.height)
                return 2;
            config.showsCursor = NO;
            config.colorSpaceName = kCGColorSpaceSRGB;
            NSNumber *key = @(screen.displayID);
            dispatch_group_enter(pending);
            [SCScreenshotManager captureImageWithFilter:filter
                                          configuration:config
                                      completionHandler:^(CGImageRef image, NSError *__unused error) {
                if (image) {
                    @synchronized (images) {
                        images[key] = (__bridge id)image;
                    }
                }
                dispatch_group_leave(pending);
            }];
        }
        if (dispatch_group_wait(pending, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) ||
            images.count != screens.count)
            return 2;
        for (SCDisplay *screen in screens) {
            CGRect bounds = screen.frame;
            NSNumber *key = @(screen.displayID);
            CGImageRef image = (__bridge CGImageRef)images[key];
            size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
            if (!w || !h || w > 64000000 / h)
                return 2;
            CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            if (!color)
                return 2;
            CGContextRef bitmap = CGBitmapContextCreate(
                NULL, w, h, 8, 4 * w, color, kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
            CGColorSpaceRelease(color);
            if (!bitmap)
                return 2;
            CGContextDrawImage(bitmap, CGRectMake(0, 0, w, h), image);
            Region windows[128];
            size_t count = 0;
            for (NSDictionary *entry in info) {
                if (count == 128)
                    break;
                if ([entry[(id)kCGWindowLayer] intValue] != 0)
                    continue;
                CGRect rect;
                if (!CGRectMakeWithDictionaryRepresentation(
                        (__bridge CFDictionaryRef)entry[(id)kCGWindowBounds], &rect))
                    continue;
                if (gs_window_region(rect, bounds, w, h, &windows[count]))
                    count++;
            }
            receive(context, w, h, CGBitmapContextGetData(bitmap), windows, count, screen.displayID);
            CGContextRelease(bitmap);
            [images removeObjectForKey:key];
        }
        return 0;
    }
}

bool gs_position(void *handle, uint32_t display) {
    NSWindow *window = (__bridge NSWindow *)handle;
    NSScreen *target = display ? nil : NSScreen.mainScreen;
    for (NSScreen *s in NSScreen.screens) {
        if ([s.deviceDescription[@"NSScreenNumber"] unsignedIntValue] == display)
            target = s;
    }
    if (!target)
        return false;
    window.collectionBehavior =
        NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    window.acceptsMouseMovedEvents = YES;
    window.level = NSStatusWindowLevel + 1;
    [window setFrame:target.frame display:NO];
    return true;
}

bool gs_chinese(void) { return [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"]; }

void gs_pin_alpha(void *handle, double alpha) {
    NSWindow *window = (__bridge NSWindow *)handle;
    window.alphaValue = alpha;
}

// Read only current pointer and modifier state, without event taps.
uint32_t gs_pin_modifiers(void) {
    NSEventModifierFlags flags = NSEvent.modifierFlags;
    return (NSEvent.pressedMouseButtons & 1) |
        ((flags & NSEventModifierFlagShift) ? 2 : 0) |
        ((flags & NSEventModifierFlagOption) ? 4 : 0);
}
