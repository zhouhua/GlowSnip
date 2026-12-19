#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <string.h>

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

#import <stdatomic.h>

static atomic_bool gs_scroll_escape = false;
static id gs_scroll_monitor = nil;
static CGPoint gs_scroll_cursor;
static bool gs_scroll_cursor_saved = false;
static NSWindowSharingType gs_scroll_sharing = NSWindowSharingReadOnly;

void gs_scroll_mode(void *handle, bool on) {
    NSWindow *window = (__bridge NSWindow *)handle;
    if (on) {
        atomic_store(&gs_scroll_escape, false);
        gs_scroll_sharing = window.sharingType;
        window.sharingType = NSWindowSharingNone;
        window.ignoresMouseEvents = YES;
        window.alphaValue = 0;
        [window makeKeyAndOrderFront:nil];
        if (!gs_scroll_monitor) {
            gs_scroll_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
                                                                       handler:^NSEvent *(NSEvent *event) {
                                                                           if (event.keyCode == 53)
                                                                               atomic_store(&gs_scroll_escape, true);
                                                                           return event;
                                                                       }];
        }
    } else {
        if (gs_scroll_monitor) {
            [NSEvent removeMonitor:gs_scroll_monitor];
            gs_scroll_monitor = nil;
        }
        window.alphaValue = 1;
        window.ignoresMouseEvents = NO;
        window.sharingType = gs_scroll_sharing;
        if (gs_scroll_cursor_saved) {
            CGWarpMouseCursorPosition(gs_scroll_cursor);
            gs_scroll_cursor_saved = false;
        }
    }
}

bool gs_scroll_escaped(void) { return atomic_load(&gs_scroll_escape); }

bool gs_accessibility(void) { return AXIsProcessTrusted(); }

uint32_t gs_window_id(void *handle) {
    return (uint32_t)((__bridge NSWindow *)handle).windowNumber;
}

int gs_scroll_wheel(uint32_t display, uint32_t x, uint32_t y, uint32_t w, uint32_t h, bool forward) {
    if (!AXIsProcessTrusted())
        return 3;
    CGRect bounds = CGDisplayBounds(display);
    size_t pixels = CGDisplayPixelsWide(display);
    if (bounds.size.width < 1 || !pixels)
        return 2;
    double scale = (double)pixels / bounds.size.width;
    CGPoint point = CGPointMake(bounds.origin.x + (x + w / 2.0) / scale,
                                bounds.origin.y + (y + h / 2.0) / scale);
    if (!gs_scroll_cursor_saved) {
        CGEventRef now = CGEventCreate(NULL);
        if (now) {
            gs_scroll_cursor = CGEventGetLocation(now);
            CFRelease(now);
            gs_scroll_cursor_saved = true;
        }
    }
    CGWarpMouseCursorPosition(point);
    CGEventRef event =
        CGEventCreateScrollWheelEvent2(NULL, kCGScrollEventUnitPixel, 1, forward ? -180 : 180, 0, 0);
    if (!event)
        return 2;
    CGEventSetLocation(event, point);
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
    return 0;
}

// Crop one display after excluding this app. `out` holds w*h*4 top-left RGBA bytes.
int gs_capture_rect(uint32_t display, uint32_t x, uint32_t y, uint32_t w, uint32_t h,
                    uint32_t exclude_window, uint8_t *out) {
    @autoreleasepool {
        if (!out || !w || !h || w > 8192 || h > 8192)
            return 2;
        if (!CGPreflightScreenCaptureAccess())
            return 1;
        __block SCShareableContent *content = nil;
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        [SCShareableContent getShareableContentExcludingDesktopWindows:YES
                                                   onScreenWindowsOnly:YES
                                                     completionHandler:^(SCShareableContent *result,
                                                                         NSError *__unused error) {
                                                       content = result;
                                                       dispatch_semaphore_signal(ready);
                                                     }];
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !content)
            return 2;
        SCDisplay *screen = nil;
        for (SCDisplay *item in content.displays) {
            if (item.displayID == display)
                screen = item;
        }
        if (!screen)
            return 2;
        SCWindow *skip = nil;
        for (SCWindow *win in content.windows) {
            if (win.windowID == exclude_window)
                skip = win;
        }
        NSArray<SCWindow *> *excluded = skip ? @[ skip ] : @[];
        SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:excluded];
        SCStreamConfiguration *config = [SCStreamConfiguration new];
        config.width = lround(screen.frame.size.width * filter.pointPixelScale);
        config.height = lround(screen.frame.size.height * filter.pointPixelScale);
        if (!config.width || !config.height || config.width > 64000000 / config.height)
            return 2;
        config.showsCursor = NO;
        config.colorSpaceName = kCGColorSpaceSRGB;
        __block CGImageRef image = nil;
        dispatch_semaphore_t shot = dispatch_semaphore_create(0);
        [SCScreenshotManager captureImageWithFilter:filter
                                      configuration:config
                                  completionHandler:^(CGImageRef shotImage, NSError *__unused error) {
                                      if (shotImage)
                                          image = CGImageRetain(shotImage);
                                      dispatch_semaphore_signal(shot);
                                  }];
        if (dispatch_semaphore_wait(shot, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !image)
            return 2;
        size_t iw = CGImageGetWidth(image), ih = CGImageGetHeight(image);
        if (!iw || !ih || (uint64_t)x + w > iw || (uint64_t)y + h > ih || iw > 64000000 / ih) {
            CGImageRelease(image);
            return 2;
        }
        CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef bitmap = CGBitmapContextCreate(
            NULL, iw, ih, 8, 4 * iw, color, kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(color);
        if (!bitmap) {
            CGImageRelease(image);
            return 2;
        }
        CGContextDrawImage(bitmap, CGRectMake(0, 0, iw, ih), image);
        CGImageRelease(image);
        uint8_t *base = CGBitmapContextGetData(bitmap);
        for (uint32_t row = 0; row < h; row++)
            memcpy(out + (size_t)row * w * 4, base + (((size_t)y + row) * iw + x) * 4, (size_t)w * 4);
        CGContextRelease(bitmap);
        return 0;
    }
}

// Read only current pointer and modifier state, without event taps.
uint32_t gs_pin_modifiers(void) {
    NSEventModifierFlags flags = NSEvent.modifierFlags;
    return (NSEvent.pressedMouseButtons & 1) |
        ((flags & NSEventModifierFlagShift) ? 2 : 0) |
        ((flags & NSEventModifierFlagOption) ? 4 : 0);
}
