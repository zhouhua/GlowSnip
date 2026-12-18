#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

typedef struct {
    uint32_t x, y, w, h;
} Region;
typedef void (*Receive)(void *, uint32_t, uint32_t, const uint8_t *, Region *, size_t, uint32_t);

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
        SCDisplay *screen = nil;
        for (SCDisplay *d in content.displays) {
            if (CGRectContainsPoint(d.frame, cursor)) {
                screen = d;
                break;
            }
        }
        if (!screen)
            return 2;
        SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:@[]];
        SCStreamConfiguration *config = [SCStreamConfiguration new];
        CGRect bounds = screen.frame;
        config.width = lround(bounds.size.width * filter.pointPixelScale);
        config.height = lround(bounds.size.height * filter.pointPixelScale);
        config.showsCursor = NO;
        config.colorSpaceName = kCGColorSpaceSRGB;
        __block id result;
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        [SCScreenshotManager captureImageWithFilter:filter
                                      configuration:config
                                  completionHandler:^(CGImageRef image, NSError *__unused error) {
                                    result = (__bridge id)image;
                                    dispatch_semaphore_signal(ready);
                                  }];
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !result)
            return 2;
        CGImageRef image = (__bridge CGImageRef)result;
        size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
        if (!w || !h || w * h > 64000000)
            return 2;
        CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef bitmap = CGBitmapContextCreate(
            NULL, w, h, 8, 4 * w, color, kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(color);
        if (!bitmap)
            return 2;
        CGContextDrawImage(bitmap, CGRectMake(0, 0, w, h), image);
        Region windows[128];
        size_t count = 0;
        NSArray *info = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
        for (NSDictionary *entry in info) {
            if (count == 128)
                break;
            if ([entry[(id)kCGWindowLayer] intValue] != 0)
                continue;
            CGRect rect;
            if (!CGRectMakeWithDictionaryRepresentation(
                    (__bridge CFDictionaryRef)entry[(id)kCGWindowBounds], &rect))
                continue;
            CGRect box = CGRectIntersection(rect, bounds);
            if (CGRectIsNull(box) || box.size.width < 12 || box.size.height < 12)
                continue;
            double sx = w / bounds.size.width, sy = h / bounds.size.height;
            uint32_t x = lround((box.origin.x - bounds.origin.x) * sx),
                     y = lround((box.origin.y - bounds.origin.y) * sy);
            windows[count++] = (Region){x, y, lround((CGRectGetMaxX(box) - bounds.origin.x) * sx) - x,
                                        lround((CGRectGetMaxY(box) - bounds.origin.y) * sy) - y};
        }
        receive(context, w, h, CGBitmapContextGetData(bitmap), windows, count, screen.displayID);
        CGContextRelease(bitmap);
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
    window.level = NSStatusWindowLevel + 1;
    [window setFrame:target.frame display:NO];
    return true;
}

bool gs_chinese(void) { return [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"]; }

void gs_pin_alpha(void *handle, double alpha) {
    NSWindow *window = (__bridge NSWindow *)handle;
    window.alphaValue = alpha;
}
