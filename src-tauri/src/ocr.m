#import <CoreGraphics/CoreGraphics.h>
#import <Vision/Vision.h>
#import <stdlib.h>
#import <string.h>

// Returns a malloc'd JSON array of text lines in top-left pixel boxes. NULL on failure.
char *gs_recognize(const uint8_t *pixels, uint32_t width, uint32_t height) {
    if (!pixels || !width || !height || width > 8192 || height > 8192) return NULL;
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef context = CGBitmapContextCreate(
        (void *)pixels, width, height, 8, (size_t)width * 4, space,
        kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(space);
    if (!context) return NULL;
    CGImageRef image = CGBitmapContextCreateImage(context);
    CGContextRelease(context);
    if (!image) return NULL;

    VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
    request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
    request.usesLanguageCorrection = YES;
    if (@available(macOS 13.0, *)) request.automaticallyDetectsLanguage = YES;
    NSError *error = nil;
    VNImageRequestHandler *handler =
        [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    BOOL ok = [handler performRequests:@[ request ] error:&error];
    CGImageRelease(image);
    if (!ok) return NULL;

    NSMutableArray *lines = [NSMutableArray array];
    for (id item in request.results) {
        if (![item isKindOfClass:[VNRecognizedTextObservation class]]) continue;
        VNRecognizedTextObservation *observed = item;
        VNRecognizedText *best = [[observed topCandidates:1] firstObject];
        if (!best.string.length) continue;
        CGRect box = observed.boundingBox;
        int x = (int)floor(box.origin.x * width);
        int y = (int)floor((1.0 - box.origin.y - box.size.height) * height);
        int w = (int)ceil(box.size.width * width);
        int h = (int)ceil(box.size.height * height);
        if (x < 0) x = 0;
        if (y < 0) y = 0;
        if (w < 1) w = 1;
        if (h < 1) h = 1;
        NSMutableArray *words = [NSMutableArray array];
        [best.string enumerateSubstringsInRange:NSMakeRange(0, best.string.length)
                                        options:NSStringEnumerationByWords | NSStringEnumerationLocalized
                                     usingBlock:^(NSString *substring, NSRange range, NSRange __unused enclosing,
                                                  BOOL *stop) {
                                       if (!substring.length) return;
                                       NSError *boxError = nil;
                                       CGRect wordBox = [best boundingBoxForRange:range error:&boxError].boundingBox;
                                       if (boxError) return;
                                       int wx = (int)floor(wordBox.origin.x * width);
                                       int wy = (int)floor((1.0 - wordBox.origin.y - wordBox.size.height) * height);
                                       int ww = (int)ceil(wordBox.size.width * width);
                                       int wh = (int)ceil(wordBox.size.height * height);
                                       if (wx < 0) wx = 0;
                                       if (wy < 0) wy = 0;
                                       if (ww < 1) ww = 1;
                                       if (wh < 1) wh = 1;
                                       [words addObject:@{
                                           @"text" : substring,
                                           @"x" : @(wx),
                                           @"y" : @(wy),
                                           @"w" : @(ww),
                                           @"h" : @(wh),
                                       }];
                                       if (words.count >= 80) *stop = YES;
                                     }];
        [lines addObject:@{
            @"text" : best.string,
            @"x" : @(x),
            @"y" : @(y),
            @"w" : @(w),
            @"h" : @(h),
            @"words" : words,
        }];
        if (lines.count >= 200) break;
    }
    NSData *data = [NSJSONSerialization dataWithJSONObject:lines options:0 error:nil];
    if (!data) return NULL;
    char *out = malloc(data.length + 1);
    if (!out) return NULL;
    memcpy(out, data.bytes, data.length);
    out[data.length] = 0;
    return out;
}
