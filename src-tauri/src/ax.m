#import <ApplicationServices/ApplicationServices.h>
#import <AppKit/AppKit.h>
#import <string.h>

typedef struct {
    uint32_t x, y, w, h;
} Region;

static bool gs_ax_box(CGRect rect, CGRect bounds, size_t w, size_t h, Region *out) {
    CGRect box = CGRectIntersection(rect, bounds);
    if (CGRectIsNull(box) || box.size.width < 8 || box.size.height < 8)
        return false;
    if (box.size.width >= bounds.size.width - 1 && box.size.height >= bounds.size.height - 1)
        return false;
    double sx = w / bounds.size.width, sy = h / bounds.size.height;
    uint32_t x = lround((box.origin.x - bounds.origin.x) * sx);
    uint32_t y = lround((box.origin.y - bounds.origin.y) * sy);
    uint32_t right = lround((CGRectGetMaxX(box) - bounds.origin.x) * sx);
    uint32_t bottom = lround((CGRectGetMaxY(box) - bounds.origin.y) * sy);
    if (right <= x || bottom <= y)
        return false;
    *out = (Region){x, y, right - x, bottom - y};
    return true;
}

static bool gs_ax_role_ok(NSString *role) {
    if (!role.length)
        return false;
    static NSSet *roles;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
      roles = [NSSet setWithArray:@[
          @"AXButton", @"AXCheckBox", @"AXRadioButton", @"AXPopUpButton", @"AXTextField",
          @"AXTextArea", @"AXComboBox", @"AXSlider", @"AXImage", @"AXStaticText", @"AXHeading",
          @"AXLink", @"AXCell", @"AXMenuButton", @"AXDisclosureTriangle"
      ]];
    });
    return [roles containsObject:role];
}

static void gs_ax_walk(AXUIElementRef node, CGRect bounds, uint32_t width, uint32_t height,
                       Region *out, size_t cap, size_t *count, int depth) {
    if (!node || *count >= cap || depth > 7)
        return;
    CFTypeRef roleRef = NULL;
    CFTypeRef posRef = NULL;
    CFTypeRef sizeRef = NULL;
    AXUIElementCopyAttributeValue(node, kAXRoleAttribute, &roleRef);
    AXUIElementCopyAttributeValue(node, kAXPositionAttribute, &posRef);
    AXUIElementCopyAttributeValue(node, kAXSizeAttribute, &sizeRef);
    NSString *role = roleRef ? (__bridge NSString *)roleRef : nil;
    CGPoint pos = CGPointZero;
    CGSize size = CGSizeZero;
    BOOL have = posRef && sizeRef && AXValueGetValue(posRef, kAXValueCGPointType, &pos) &&
                AXValueGetValue(sizeRef, kAXValueCGSizeType, &size);
    if (have && gs_ax_role_ok(role) && *count < cap) {
        Region box;
        if (gs_ax_box(CGRectMake(pos.x, pos.y, size.width, size.height), bounds, width, height, &box))
            out[(*count)++] = box;
    }
    if (roleRef)
        CFRelease(roleRef);
    if (posRef)
        CFRelease(posRef);
    if (sizeRef)
        CFRelease(sizeRef);
    CFTypeRef kidsRef = NULL;
    if (AXUIElementCopyAttributeValue(node, kAXChildrenAttribute, &kidsRef) != kAXErrorSuccess ||
        !kidsRef)
        return;
    NSArray *kids = (__bridge NSArray *)kidsRef;
    NSUInteger n = MIN(kids.count, 40);
    for (NSUInteger i = 0; i < n && *count < cap; i++)
        gs_ax_walk((__bridge AXUIElementRef)kids[i], bounds, width, height, out, cap, count,
                   depth + 1);
    CFRelease(kidsRef);
}

size_t gs_ax_regions(uint32_t display, uint32_t width, uint32_t height, Region *out, size_t cap) {
    if (!out || !cap || !width || !height || !AXIsProcessTrusted())
        return 0;
    CGRect bounds = CGDisplayBounds(display);
    if (bounds.size.width < 1 || bounds.size.height < 1)
        return 0;
    size_t count = 0;
    NSArray *apps = NSWorkspace.sharedWorkspace.runningApplications;
    for (NSRunningApplication *app in apps) {
        if (count >= cap)
            break;
        if (app.activationPolicy != NSApplicationActivationPolicyRegular)
            continue;
        AXUIElementRef ax = AXUIElementCreateApplication(app.processIdentifier);
        if (!ax)
            continue;
        CFTypeRef windowsRef = NULL;
        if (AXUIElementCopyAttributeValue(ax, kAXWindowsAttribute, &windowsRef) == kAXErrorSuccess &&
            windowsRef) {
            NSArray *windows = (__bridge NSArray *)windowsRef;
            for (id win in windows) {
                if (count >= cap)
                    break;
                gs_ax_walk((__bridge AXUIElementRef)win, bounds, width, height, out, cap, &count, 0);
            }
            CFRelease(windowsRef);
        }
        CFRelease(ax);
    }
    return count;
}
