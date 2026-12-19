#import <AVFoundation/AVFoundation.h>
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AudioToolbox/AudioToolbox.h>
#import <CoreMedia/CoreMedia.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <os/lock.h>
#import <string.h>

@interface GsMovie : NSObject
@property(nonatomic, strong) AVAssetWriter *writer;
@property(nonatomic, strong) AVAssetWriterInput *input;
@property(nonatomic, strong) AVAssetWriterInput *audio;
@property(nonatomic, strong) AVAssetWriterInputPixelBufferAdaptor *adaptor;
@property(nonatomic) int32_t width;
@property(nonatomic) int32_t height;
@property(nonatomic) BOOL open;
@end

@implementation GsMovie
@end

static void gs_bgra(uint8_t *dst, size_t stride, const uint8_t *rgba, int32_t width, int32_t height) {
    for (int32_t y = 0; y < height; y++) {
        uint8_t *row = dst + (size_t)y * stride;
        const uint8_t *src = rgba + (size_t)y * (size_t)width * 4;
        for (int32_t x = 0; x < width; x++) {
            row[x * 4] = src[x * 4 + 2];
            row[x * 4 + 1] = src[x * 4 + 1];
            row[x * 4 + 2] = src[x * 4];
            row[x * 4 + 3] = 255;
        }
    }
}

void *gs_movie_open(const char *path, int32_t width, int32_t height, bool audio, int32_t quality) {
    if (!path || width < 2 || height < 2 || (width & 1) || (height & 1))
        return NULL;
    NSError *error = nil;
    NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
    [[NSFileManager defaultManager] removeItemAtURL:url error:nil];
    AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeMPEG4 error:&error];
    if (!writer)
        return NULL;
    NSInteger rate = (NSInteger)width * height * 8;
    if (quality == 50)
        rate = rate / 2;
    else if (quality == 150)
        rate = rate + rate / 2;
    if (rate < 2 * 1000 * 1000)
        rate = 2 * 1000 * 1000;
    NSDictionary *settings = @{
        AVVideoCodecKey : AVVideoCodecTypeH264,
        AVVideoWidthKey : @(width),
        AVVideoHeightKey : @(height),
        AVVideoCompressionPropertiesKey : @{
            AVVideoAverageBitRateKey : @(rate),
            AVVideoProfileLevelKey : AVVideoProfileLevelH264HighAutoLevel,
            AVVideoMaxKeyFrameIntervalKey : @60,
        },
    };
    AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo
                                                                     outputSettings:settings];
    input.expectsMediaDataInRealTime = YES;
    NSDictionary *buffer = @{
        (id)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_32BGRA),
        (id)kCVPixelBufferWidthKey : @(width),
        (id)kCVPixelBufferHeightKey : @(height),
    };
    AVAssetWriterInputPixelBufferAdaptor *adaptor =
        [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input
                                                                          sourcePixelBufferAttributes:buffer];
    if (![writer canAddInput:input])
        return NULL;
    [writer addInput:input];
    AVAssetWriterInput *sound = nil;
    if (audio) {
        NSDictionary *pcm = @{
            AVFormatIDKey : @(kAudioFormatMPEG4AAC),
            AVSampleRateKey : @48000,
            AVNumberOfChannelsKey : @2,
            AVEncoderBitRateKey : @128000,
        };
        sound = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio outputSettings:pcm];
        sound.expectsMediaDataInRealTime = YES;
        if (![writer canAddInput:sound])
            return NULL;
        [writer addInput:sound];
    }
    GsMovie *movie = [GsMovie new];
    movie.writer = writer;
    movie.input = input;
    movie.audio = sound;
    movie.adaptor = adaptor;
    movie.width = width;
    movie.height = height;
    return (__bridge_retained void *)movie;
}

bool gs_movie_frame(void *handle, const uint8_t *rgba, int64_t pts_ms) {
    GsMovie *movie = (__bridge GsMovie *)handle;
    if (!movie || !rgba || movie.writer.status == AVAssetWriterStatusFailed)
        return false;
    if (!movie.open) {
        if (![movie.writer startWriting])
            return false;
        [movie.writer startSessionAtSourceTime:kCMTimeZero];
        movie.open = YES;
    }
    if (!movie.input.readyForMoreMediaData)
        return false;
    CVPixelBufferRef pixel = NULL;
    CVReturn made = CVPixelBufferPoolCreatePixelBuffer(NULL, movie.adaptor.pixelBufferPool, &pixel);
    if (made != kCVReturnSuccess || !pixel)
        return false;
    CVPixelBufferLockBaseAddress(pixel, 0);
    gs_bgra(CVPixelBufferGetBaseAddress(pixel), CVPixelBufferGetBytesPerRow(pixel), rgba, movie.width,
            movie.height);
    CVPixelBufferUnlockBaseAddress(pixel, 0);
    BOOL ok = [movie.adaptor appendPixelBuffer:pixel
                           withPresentationTime:CMTimeMake(pts_ms < 0 ? 0 : pts_ms, 1000)];
    CVPixelBufferRelease(pixel);
    return ok;
}

bool gs_movie_pcm(void *handle, const int16_t *pcm, uint32_t frames, int64_t pts_ms) {
    GsMovie *movie = (__bridge GsMovie *)handle;
    if (!movie || !movie.audio || !pcm || !frames)
        return false;
    if (!movie.open) {
        if (![movie.writer startWriting])
            return false;
        [movie.writer startSessionAtSourceTime:kCMTimeZero];
        movie.open = YES;
    }
    if (!movie.audio.readyForMoreMediaData)
        return true;
    AudioStreamBasicDescription asbd = {0};
    asbd.mSampleRate = 48000;
    asbd.mFormatID = kAudioFormatLinearPCM;
    asbd.mFormatFlags = kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked;
    asbd.mBytesPerPacket = 4;
    asbd.mFramesPerPacket = 1;
    asbd.mBytesPerFrame = 4;
    asbd.mChannelsPerFrame = 2;
    asbd.mBitsPerChannel = 16;
    CMAudioFormatDescriptionRef format = NULL;
    if (CMAudioFormatDescriptionCreate(NULL, &asbd, 0, NULL, 0, NULL, NULL, &format) != noErr)
        return false;
    CMBlockBufferRef block = NULL;
    size_t bytes = (size_t)frames * 4;
    if (CMBlockBufferCreateWithMemoryBlock(NULL, NULL, bytes, NULL, NULL, 0, bytes, 0, &block) != noErr) {
        CFRelease(format);
        return false;
    }
    CMBlockBufferReplaceDataBytes(pcm, block, 0, bytes);
    CMSampleBufferRef sample = NULL;
    CMSampleTimingInfo timing = {
        .duration = CMTimeMake(1, 48000),
        .presentationTimeStamp = CMTimeMake(pts_ms < 0 ? 0 : pts_ms, 1000),
        .decodeTimeStamp = kCMTimeInvalid,
    };
    OSStatus made = CMSampleBufferCreate(NULL, block, true, NULL, NULL, format, frames, 1, &timing, 0,
                                        NULL, &sample);
    CFRelease(block);
    CFRelease(format);
    if (made != noErr || !sample)
        return false;
    BOOL ok = [movie.audio appendSampleBuffer:sample];
    CFRelease(sample);
    return ok;
}

bool gs_movie_finish(void *handle) {
    GsMovie *movie = (__bridge_transfer GsMovie *)handle;
    if (!movie)
        return false;
    [movie.input markAsFinished];
    if (movie.audio)
        [movie.audio markAsFinished];
    if (!movie.open)
        return false;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [movie.writer finishWritingWithCompletionHandler:^{
      dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC));
    return movie.writer.status == AVAssetWriterStatusCompleted;
}

@interface GsLive : NSObject <SCStreamOutput>
@property(nonatomic, strong) SCStream *stream;
@property(nonatomic, strong) NSData *frame;
@property(nonatomic) uint64_t generation;
@property(nonatomic) uint32_t width;
@property(nonatomic) uint32_t height;
- (BOOL)copyFrame:(uint8_t *)out
         capacity:(uint32_t)capacity
            width:(uint32_t *)width
           height:(uint32_t *)height
       generation:(uint64_t *)generation;
@end

@implementation GsLive {
    os_unfair_lock lock;
}
- (instancetype)init {
    self = [super init];
    if (self)
        lock = OS_UNFAIR_LOCK_INIT;
    return self;
}
- (BOOL)copyFrame:(uint8_t *)out
         capacity:(uint32_t)capacity
            width:(uint32_t *)width
           height:(uint32_t *)height
       generation:(uint64_t *)generation {
    os_unfair_lock_lock(&lock);
    NSData *frame = self.frame;
    uint64_t gen = self.generation;
    uint32_t w = self.width;
    uint32_t h = self.height;
    os_unfair_lock_unlock(&lock);
    if (!frame || gen == 0 || *generation == gen)
        return NO;
    if ((size_t)w * h * 4 > capacity || frame.length < (size_t)w * h * 4)
        return NO;
    memcpy(out, frame.bytes, (size_t)w * h * 4);
    *width = w;
    *height = h;
    *generation = gen;
    return YES;
}
- (void)stream:(SCStream *)stream
    didOutputSampleBuffer:(CMSampleBufferRef)sample
                   ofType:(SCStreamOutputType)type {
    (void)stream;
    if (type != SCStreamOutputTypeScreen || !CMSampleBufferDataIsReady(sample))
        return;
    CVImageBufferRef image = CMSampleBufferGetImageBuffer(sample);
    if (!image || CVPixelBufferGetPixelFormatType(image) != kCVPixelFormatType_32BGRA)
        return;
    uint32_t width = (uint32_t)CVPixelBufferGetWidth(image);
    uint32_t height = (uint32_t)CVPixelBufferGetHeight(image);
    if (!width || !height || width > 8192 || height > 8192)
        return;
    CVPixelBufferLockBaseAddress(image, kCVPixelBufferLock_ReadOnly);
    size_t stride = CVPixelBufferGetBytesPerRow(image);
    uint8_t *src = CVPixelBufferGetBaseAddress(image);
    NSMutableData *copy = [NSMutableData dataWithLength:(size_t)width * height * 4];
    uint8_t *dst = copy.mutableBytes;
    for (uint32_t y = 0; y < height; y++) {
        uint8_t *s = src + y * stride;
        uint8_t *d = dst + (size_t)y * width * 4;
        for (uint32_t x = 0; x < width; x++) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
            s += 4;
            d += 4;
        }
    }
    CVPixelBufferUnlockBaseAddress(image, kCVPixelBufferLock_ReadOnly);
    os_unfair_lock_lock(&lock);
    self.frame = copy;
    self.width = width;
    self.height = height;
    self.generation += 1;
    os_unfair_lock_unlock(&lock);
}
@end

static SCDisplay *gs_display(SCShareableContent *content, uint32_t display) {
    for (SCDisplay *item in content.displays) {
        if (item.displayID == display)
            return item;
    }
    return nil;
}

bool gs_screen_ok(void) { return CGPreflightScreenCaptureAccess(); }

void *gs_live_open(uint32_t display, uint32_t x, uint32_t y, uint32_t w, uint32_t h, uint32_t exclude,
                   bool cursor) {
    if (!w || !h || !CGPreflightScreenCaptureAccess())
        return NULL;
    __block SCShareableContent *content = nil;
    dispatch_semaphore_t ready = dispatch_semaphore_create(0);
    [SCShareableContent
        getShareableContentExcludingDesktopWindows:YES
                               onScreenWindowsOnly:YES
                                 completionHandler:^(SCShareableContent *result, NSError *__unused error) {
                                   content = result;
                                   dispatch_semaphore_signal(ready);
                                 }];
    if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !content)
        return NULL;
    SCDisplay *screen = gs_display(content, display);
    if (!screen || screen.frame.size.width < 1)
        return NULL;
    NSMutableArray<SCWindow *> *excluded = [NSMutableArray array];
    pid_t me = [NSProcessInfo processInfo].processIdentifier;
    for (SCWindow *win in content.windows) {
        if (win.windowID == exclude || win.owningApplication.processID == me)
            [excluded addObject:win];
    }
    SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:excluded];
    double scale = (double)CGDisplayPixelsWide(display) / screen.frame.size.width;
    if (scale < 0.5)
        scale = filter.pointPixelScale;
    SCStreamConfiguration *config = [SCStreamConfiguration new];
    config.width = w;
    config.height = h;
    config.sourceRect = CGRectMake(x / scale, y / scale, w / scale, h / scale);
    config.showsCursor = cursor;
    config.minimumFrameInterval = CMTimeMake(1, 30);
    config.queueDepth = 3;
    config.pixelFormat = kCVPixelFormatType_32BGRA;
    config.colorSpaceName = kCGColorSpaceSRGB;
    GsLive *live = [GsLive new];
    live.width = w;
    live.height = h;
    NSError *error = nil;
    live.stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:nil];
    dispatch_queue_t queue = dispatch_queue_create("app.glowsnip.record", DISPATCH_QUEUE_SERIAL);
    if (![live.stream addStreamOutput:live type:SCStreamOutputTypeScreen sampleHandlerQueue:queue error:&error])
        return NULL;
    dispatch_semaphore_t started = dispatch_semaphore_create(0);
    __block BOOL ok = NO;
    [live.stream startCaptureWithCompletionHandler:^(NSError *startError) {
      ok = startError == nil;
      dispatch_semaphore_signal(started);
    }];
    if (dispatch_semaphore_wait(started, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !ok)
        return NULL;
    return (__bridge_retained void *)live;
}

bool gs_live_pull(void *handle, uint8_t *out, uint32_t capacity, uint32_t *width, uint32_t *height,
                  uint64_t *generation) {
    GsLive *live = (__bridge GsLive *)handle;
    if (!live || !out)
        return false;
    return [live copyFrame:out capacity:capacity width:width height:height generation:generation];
}

void gs_live_close(void *handle) {
    GsLive *live = (__bridge_transfer GsLive *)handle;
    if (!live.stream)
        return;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [live.stream stopCaptureWithCompletionHandler:^(NSError *__unused error) {
      dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));
}

static CGRect gs_saved_frame;
static bool gs_saved_frame_on = false;
static NSWindowSharingType gs_saved_sharing = NSWindowSharingReadOnly;

bool gs_record_pointer(uint32_t display, uint32_t rx, uint32_t ry, int32_t *x, int32_t *y,
                       bool *left, bool *right) {
    CGEventRef event = CGEventCreate(NULL);
    if (!event || !x || !y)
        return false;
    CGPoint cursor = CGEventGetLocation(event);
    CFRelease(event);
    CGRect bounds = CGDisplayBounds(display);
    if (bounds.size.width < 1 || bounds.size.height < 1)
        return false;
    double scale = (double)CGDisplayPixelsWide(display) / bounds.size.width;
    *x = (int32_t)lround((cursor.x - bounds.origin.x) * scale) - (int32_t)rx;
    *y = (int32_t)lround((cursor.y - bounds.origin.y) * scale) - (int32_t)ry;
    if (left)
        *left = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft);
    if (right)
        *right =
            CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonRight);
    return true;
}

const char *gs_front_app(void) {
    static char name[256];
    name[0] = 0;
    NSString *bundle = NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier;
    if (bundle.UTF8String) {
        strncpy(name, bundle.UTF8String, sizeof(name) - 1);
        name[sizeof(name) - 1] = 0;
    }
    return name;
}

bool gs_record_combo(char *out, uint32_t cap) {
    if (!out || cap < 8)
        return false;
    out[0] = 0;
    CGEventFlags flags = CGEventSourceFlagsState(kCGEventSourceStateCombinedSessionState);
    bool cmd = (flags & kCGEventFlagMaskCommand) != 0;
    bool shift = (flags & kCGEventFlagMaskShift) != 0;
    bool alt = (flags & kCGEventFlagMaskAlternate) != 0;
    bool ctrl = (flags & kCGEventFlagMaskControl) != 0;
    if (!cmd && !shift && !alt && !ctrl)
        return false;
    static const struct {
        CGKeyCode code;
        const char *name;
    } keys[] = {{0, "A"},  {1, "S"},  {2, "D"},  {3, "F"},  {4, "H"},  {5, "G"},  {6, "Z"},
                {7, "X"},  {8, "C"},  {9, "V"},  {11, "B"}, {12, "Q"}, {13, "W"}, {14, "E"},
                {15, "R"}, {16, "Y"}, {17, "T"}, {18, "1"}, {19, "2"}, {20, "3"}, {21, "4"},
                {22, "6"}, {23, "5"}, {24, "="}, {25, "9"}, {26, "7"}, {27, "-"}, {28, "8"},
                {29, "0"}, {31, "O"}, {32, "U"}, {34, "I"}, {35, "P"}, {37, "L"}, {38, "J"},
                {40, "K"}, {45, "N"}, {46, "M"}, {122, "F1"}, {120, "F2"}, {99, "F3"}, {118, "F4"},
                {96, "F5"}, {97, "F6"}, {98, "F7"}, {100, "F8"}, {101, "F9"}, {109, "F10"},
                {103, "F11"}, {111, "F12"}};
    const char *hit = NULL;
    for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++) {
        if (CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState, keys[i].code)) {
            hit = keys[i].name;
            break;
        }
    }
    if (!hit)
        return false;
    char text[64];
    text[0] = 0;
    if (ctrl)
        strcat(text, "Ctrl+");
    if (alt)
        strcat(text, "Alt+");
    if (shift)
        strcat(text, "Shift+");
    if (cmd)
        strcat(text, "Cmd+");
    strcat(text, hit);
    strncpy(out, text, cap - 1);
    out[cap - 1] = 0;
    return true;
}

bool gs_copy_file(const char *path) {
    if (!path)
        return false;
    NSString *file = [NSString stringWithUTF8String:path];
    if (!file.length)
        return false;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    return [board writeObjects:@[ [NSURL fileURLWithPath:file] ]];
}

void gs_record_chrome(void *handle, bool on) {
    NSWindow *window = (__bridge NSWindow *)handle;
    if (on) {
        if (!gs_saved_frame_on) {
            gs_saved_frame = window.frame;
            gs_saved_sharing = window.sharingType;
            gs_saved_frame_on = true;
        }
        window.sharingType = NSWindowSharingNone;
        NSScreen *screen = window.screen ?: NSScreen.mainScreen;
        NSRect vis = screen.visibleFrame;
        CGFloat width = 560;
        CGFloat height = 72;
        NSRect bar = NSMakeRect(NSMidX(vis) - width / 2, NSMinY(vis) + 28, width, height);
        [window setFrame:bar display:YES];
    } else if (gs_saved_frame_on) {
        window.sharingType = gs_saved_sharing;
        [window setFrame:gs_saved_frame display:YES];
        gs_saved_frame_on = false;
    }
}
