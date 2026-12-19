#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <os/lock.h>
#import <string.h>

static const int kRate = 48000;
static const int kCh = 2;

@interface GsAudio : NSObject <SCStreamOutput, AVCaptureAudioDataOutputSampleBufferDelegate>
@property(nonatomic, strong) SCStream *stream;
@property(nonatomic, strong) AVCaptureSession *session;
@property(nonatomic, strong) NSMutableData *system;
@property(nonatomic, strong) NSMutableData *mic;
@property(nonatomic) BOOL micOn;
@end

@implementation GsAudio {
    os_unfair_lock lock;
}
- (instancetype)init {
    self = [super init];
    if (self) {
        lock = OS_UNFAIR_LOCK_INIT;
        self.system = [NSMutableData data];
        self.mic = [NSMutableData data];
        self.micOn = NO;
    }
    return self;
}
- (void)append:(NSMutableData *)dst samples:(const int16_t *)samples frames:(uint32_t)frames {
    if (!samples || !frames)
        return;
    os_unfair_lock_lock(&lock);
    [dst appendBytes:samples length:(NSUInteger)frames * kCh * sizeof(int16_t)];
    NSUInteger cap = (NSUInteger)kRate * kCh * sizeof(int16_t) * 2;
    if (dst.length > cap)
        [dst replaceBytesInRange:NSMakeRange(0, dst.length - cap) withBytes:NULL length:0];
    os_unfair_lock_unlock(&lock);
}
- (void)take:(int16_t *)out frames:(uint32_t)frames {
    memset(out, 0, (size_t)frames * kCh * sizeof(int16_t));
    os_unfair_lock_lock(&lock);
    uint32_t sysFrames = (uint32_t)(self.system.length / (kCh * sizeof(int16_t)));
    uint32_t micFrames = self.micOn ? (uint32_t)(self.mic.length / (kCh * sizeof(int16_t))) : 0;
    uint32_t n = frames;
    if (sysFrames && sysFrames < n)
        n = sysFrames;
    if (self.micOn && micFrames && micFrames < n)
        n = micFrames;
    if (!sysFrames && !(self.micOn && micFrames))
        n = 0;
    const int16_t *sys = self.system.bytes;
    const int16_t *mic = self.mic.bytes;
    for (uint32_t i = 0; i < n * kCh; i++) {
        int32_t v = 0;
        if (sysFrames)
            v += sys[i];
        if (self.micOn && micFrames)
            v += mic[i];
        if (v > 32767)
            v = 32767;
        if (v < -32768)
            v = -32768;
        out[i] = (int16_t)v;
    }
    if (sysFrames)
        [self.system replaceBytesInRange:NSMakeRange(0, (NSUInteger)n * kCh * sizeof(int16_t))
                               withBytes:NULL
                                  length:0];
    if (micFrames)
        [self.mic replaceBytesInRange:NSMakeRange(0, (NSUInteger)n * kCh * sizeof(int16_t))
                            withBytes:NULL
                               length:0];
    os_unfair_lock_unlock(&lock);
}
- (void)ingest:(CMSampleBufferRef)sample into:(NSMutableData *)dst {
    if (!CMSampleBufferDataIsReady(sample))
        return;
    CMFormatDescriptionRef format = CMSampleBufferGetFormatDescription(sample);
    const AudioStreamBasicDescription *asbd =
        format ? CMAudioFormatDescriptionGetStreamBasicDescription(format) : NULL;
    CMBlockBufferRef block = CMSampleBufferGetDataBuffer(sample);
    if (!asbd || !block)
        return;
    size_t length = 0;
    char *data = NULL;
    if (CMBlockBufferGetDataPointer(block, 0, NULL, &length, &data) != kCMBlockBufferNoErr || !data)
        return;
    int channels = asbd->mChannelsPerFrame > 0 ? (int)asbd->mChannelsPerFrame : 1;
    BOOL flt = (asbd->mFormatFlags & kAudioFormatFlagIsFloat) != 0;
    int bits = (int)asbd->mBitsPerChannel;
    uint32_t frames = 0;
    if (flt && bits == 32)
        frames = (uint32_t)(length / (sizeof(float) * (size_t)channels));
    else if (bits == 16)
        frames = (uint32_t)(length / (sizeof(int16_t) * (size_t)channels));
    else
        return;
    if (!frames)
        return;
    NSMutableData *converted = [NSMutableData dataWithLength:(NSUInteger)frames * kCh * sizeof(int16_t)];
    int16_t *out = converted.mutableBytes;
    for (uint32_t i = 0; i < frames; i++) {
        float left = 0, right = 0;
        if (flt && bits == 32) {
            const float *src = (const float *)data;
            left = src[i * channels];
            right = channels > 1 ? src[i * channels + 1] : left;
        } else {
            const int16_t *src = (const int16_t *)data;
            left = src[i * channels] / 32768.f;
            right = channels > 1 ? src[i * channels + 1] / 32768.f : left;
        }
        int32_t l = (int32_t)lrintf(left * 32767.f);
        int32_t r = (int32_t)lrintf(right * 32767.f);
        if (l > 32767)
            l = 32767;
        if (l < -32768)
            l = -32768;
        if (r > 32767)
            r = 32767;
        if (r < -32768)
            r = -32768;
        out[i * 2] = (int16_t)l;
        out[i * 2 + 1] = (int16_t)r;
    }
    [self append:dst samples:converted.bytes frames:frames];
}
- (void)stream:(SCStream *)stream
    didOutputSampleBuffer:(CMSampleBufferRef)sample
                   ofType:(SCStreamOutputType)type {
    (void)stream;
    if (type == SCStreamOutputTypeAudio)
        [self ingest:sample into:self.system];
}
- (void)captureOutput:(AVCaptureOutput *)output
    didOutputSampleBuffer:(CMSampleBufferRef)sample
           fromConnection:(AVCaptureConnection *)connection {
    (void)output;
    (void)connection;
    if (self.micOn)
        [self ingest:sample into:self.mic];
}
@end

int gs_mic_status(void) {
    switch ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]) {
    case AVAuthorizationStatusAuthorized:
        return 2;
    case AVAuthorizationStatusDenied:
    case AVAuthorizationStatusRestricted:
        return 1;
    default:
        return 0;
    }
}

bool gs_mic_request(void) {
    int status = gs_mic_status();
    if (status == 2)
        return true;
    if (status == 1)
        return false;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    __block BOOL ok = NO;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio
                             completionHandler:^(BOOL granted) {
                               ok = granted;
                               dispatch_semaphore_signal(done);
                             }];
    dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC));
    return ok;
}

void *gs_audio_open(bool system, bool mic) {
    if (!system && !mic)
        return NULL;
    GsAudio *audio = [GsAudio new];
    audio.micOn = mic;
    if (system) {
        if (!CGPreflightScreenCaptureAccess())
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
        if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) ||
            !content.displays.count)
            return NULL;
        SCDisplay *screen = content.displays.firstObject;
        SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:@[]];
        SCStreamConfiguration *config = [SCStreamConfiguration new];
        config.width = 2;
        config.height = 2;
        config.minimumFrameInterval = CMTimeMake(1, 2);
        config.capturesAudio = YES;
        config.excludesCurrentProcessAudio = YES;
        config.sampleRate = kRate;
        config.channelCount = kCh;
        NSError *error = nil;
        audio.stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:nil];
        dispatch_queue_t queue = dispatch_queue_create("app.glowsnip.audio", DISPATCH_QUEUE_SERIAL);
        if (![audio.stream addStreamOutput:audio
                                      type:SCStreamOutputTypeAudio
                        sampleHandlerQueue:queue
                                     error:&error])
            return NULL;
        dispatch_semaphore_t started = dispatch_semaphore_create(0);
        __block BOOL ok = NO;
        [audio.stream startCaptureWithCompletionHandler:^(NSError *startError) {
          ok = startError == nil;
          dispatch_semaphore_signal(started);
        }];
        if (dispatch_semaphore_wait(started, dispatch_time(DISPATCH_TIME_NOW, 8 * NSEC_PER_SEC)) || !ok)
            return NULL;
    }
    if (mic) {
        AVCaptureDevice *device = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeAudio];
        if (!device)
            return NULL;
        NSError *error = nil;
        AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:device error:&error];
        if (!input)
            return NULL;
        AVCaptureAudioDataOutput *output = [AVCaptureAudioDataOutput new];
        dispatch_queue_t queue = dispatch_queue_create("app.glowsnip.mic", DISPATCH_QUEUE_SERIAL);
        [output setSampleBufferDelegate:audio queue:queue];
        audio.session = [AVCaptureSession new];
        if ([audio.session canAddInput:input])
            [audio.session addInput:input];
        if ([audio.session canAddOutput:output])
            [audio.session addOutput:output];
        [audio.session startRunning];
    }
    return (__bridge_retained void *)audio;
}

uint32_t gs_audio_pull(void *handle, int16_t *out, uint32_t frames) {
    GsAudio *audio = (__bridge GsAudio *)handle;
    if (!audio || !out || !frames)
        return 0;
    [audio take:out frames:frames];
    return frames;
}

void gs_audio_mic(void *handle, bool on) {
    GsAudio *audio = (__bridge GsAudio *)handle;
    if (audio)
        audio.micOn = on;
}

void gs_audio_close(void *handle) {
    GsAudio *audio = (__bridge_transfer GsAudio *)handle;
    if (!audio)
        return;
    if (audio.session)
        [audio.session stopRunning];
    if (!audio.stream)
        return;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [audio.stream stopCaptureWithCompletionHandler:^(NSError *__unused error) {
      dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));
}
