#import <Foundation/Foundation.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef void (*gs_chunk_fn)(void *ctx, const uint8_t *bytes, size_t len);
typedef int (*gs_cancel_fn)(void *ctx);

@interface GsStream : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) NSMutableData *data;
@property(nonatomic, assign) NSInteger status;
@property(nonatomic, assign) BOOL failed;
@property(nonatomic, assign) BOOL finished;
@property(nonatomic, assign) void *ctx;
@property(nonatomic, assign) gs_chunk_fn chunk;
@property(nonatomic, assign) gs_cancel_fn cancel;
@property(nonatomic, assign) BOOL followRedirects;
@property(nonatomic, assign) NSInteger hops;
@property(nonatomic, strong) NSURLSessionDataTask *task;
@end

@implementation GsStream
- (void)URLSession:(NSURLSession *)session
                          task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
                    newRequest:(NSURLRequest *)request
             completionHandler:(void (^)(NSURLRequest *_Nullable))completionHandler {
    (void)session;
    (void)task;
    (void)response;
    if (!self.followRedirects || self.hops >= 5) {
        completionHandler(nil);
        return;
    }
    NSString *scheme = request.URL.scheme.lowercaseString;
    if (![scheme isEqualToString:@"https"]) {
        completionHandler(nil);
        return;
    }
    self.hops += 1;
    completionHandler(request);
}
- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)dataTask
didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition disposition))completionHandler {
    (void)session;
    (void)dataTask;
    if (![response isKindOfClass:[NSHTTPURLResponse class]]) {
        self.failed = YES;
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    self.status = ((NSHTTPURLResponse *)response).statusCode;
    completionHandler(NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)dataTask
    didReceiveData:(NSData *)data {
    (void)session;
    (void)dataTask;
    if (self.cancel && self.cancel(self.ctx)) {
        self.failed = YES;
        [self.task cancel];
        return;
    }
    if (self.data.length + data.length > 2000000) {
        self.failed = YES;
        [self.task cancel];
        return;
    }
    [self.data appendData:data];
    if (self.chunk && data.length)
        self.chunk(self.ctx, data.bytes, data.length);
}
- (void)URLSession:(NSURLSession *)session
                    task:(NSURLSessionTask *)task
    didCompleteWithError:(NSError *)error {
    (void)session;
    (void)task;
    if (error)
        self.failed = YES;
    self.finished = YES;
}
@end

int gs_http_stream(const char *url,
                   const char *headers,
                   const char *body,
                   gs_chunk_fn chunk,
                   gs_cancel_fn cancel,
                   void *ctx,
                   char **out,
                   size_t *out_len) {
    if (!url || !body || !out || !out_len)
        return -1;
    *out = NULL;
    *out_len = 0;
    @autoreleasepool {
        NSURL *parsed = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
        if (!parsed)
            return -1;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:parsed];
        request.HTTPMethod = @"POST";
        request.HTTPBody = [NSData dataWithBytes:body length:strlen(body)];
        request.timeoutInterval = 60;
        [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
        if (headers) {
            NSString *all = [NSString stringWithUTF8String:headers];
            for (NSString *line in [all componentsSeparatedByString:@"\n"]) {
                NSRange split = [line rangeOfString:@":"];
                if (split.location == NSNotFound)
                    continue;
                NSString *name = [[line substringToIndex:split.location]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                NSString *value = [[line substringFromIndex:split.location + 1]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                if (name.length)
                    [request setValue:value forHTTPHeaderField:name];
            }
        }
        NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        config.timeoutIntervalForRequest = 60;
        config.HTTPCookieStorage = nil;
        GsStream *delegate = [GsStream new];
        delegate.data = [NSMutableData data];
        delegate.ctx = ctx;
        delegate.chunk = chunk;
        delegate.cancel = cancel;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                             delegate:delegate
                                                        delegateQueue:nil];
        delegate.task = [session dataTaskWithRequest:request];
        [delegate.task resume];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:61];
        while (!delegate.finished && deadline.timeIntervalSinceNow > 0) {
            if (cancel && cancel(ctx)) {
                [delegate.task cancel];
                delegate.failed = YES;
                break;
            }
            [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode
                                     beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        }
        if (!delegate.finished) {
            [delegate.task cancel];
            delegate.failed = YES;
        }
        [session finishTasksAndInvalidate];
        if (delegate.failed || delegate.status < 200 || delegate.status > 299 ||
            delegate.data.length == 0)
            return -1;
        char *copy = malloc(delegate.data.length + 1);
        if (!copy)
            return -1;
        memcpy(copy, delegate.data.bytes, delegate.data.length);
        copy[delegate.data.length] = 0;
        *out = copy;
        *out_len = delegate.data.length;
        return 0;
    }
}

int gs_http_get(const char *url,
                const char *headers,
                gs_cancel_fn cancel,
                void *ctx,
                char **out,
                size_t *out_len) {
    if (!url || !out || !out_len)
        return -1;
    *out = NULL;
    *out_len = 0;
    @autoreleasepool {
        NSURL *parsed = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
        if (!parsed)
            return -1;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:parsed];
        request.HTTPMethod = @"GET";
        request.timeoutInterval = 30;
        if (headers) {
            NSString *all = [NSString stringWithUTF8String:headers];
            for (NSString *line in [all componentsSeparatedByString:@"\n"]) {
                NSRange split = [line rangeOfString:@":"];
                if (split.location == NSNotFound)
                    continue;
                NSString *name = [[line substringToIndex:split.location]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                NSString *value = [[line substringFromIndex:split.location + 1]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                if (name.length)
                    [request setValue:value forHTTPHeaderField:name];
            }
        }
        NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        config.timeoutIntervalForRequest = 30;
        config.HTTPCookieStorage = nil;
        GsStream *delegate = [GsStream new];
        delegate.data = [NSMutableData data];
        delegate.ctx = ctx;
        delegate.chunk = NULL;
        delegate.cancel = cancel;
        delegate.followRedirects = YES;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                             delegate:delegate
                                                        delegateQueue:nil];
        delegate.task = [session dataTaskWithRequest:request];
        [delegate.task resume];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:31];
        while (!delegate.finished && deadline.timeIntervalSinceNow > 0) {
            if (cancel && cancel(ctx)) {
                [delegate.task cancel];
                delegate.failed = YES;
                break;
            }
            [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode
                                     beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        }
        if (!delegate.finished) {
            [delegate.task cancel];
            delegate.failed = YES;
        }
        [session finishTasksAndInvalidate];
        if (delegate.failed || delegate.status < 200 || delegate.status > 299 ||
            delegate.data.length == 0)
            return -1;
        char *copy = malloc(delegate.data.length + 1);
        if (!copy)
            return -1;
        memcpy(copy, delegate.data.bytes, delegate.data.length);
        copy[delegate.data.length] = 0;
        *out = copy;
        *out_len = delegate.data.length;
        return 0;
    }
}

int gs_http_exchange(const char *method,
                     const char *url,
                     const char *headers,
                     const char *body,
                     gs_cancel_fn cancel,
                     void *ctx,
                     char **out,
                     size_t *out_len,
                     int *status) {
    if (!method || !url || !out || !out_len || !status)
        return -1;
    *out = NULL;
    *out_len = 0;
    *status = 0;
    @autoreleasepool {
        NSURL *parsed = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
        if (!parsed)
            return -1;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:parsed];
        request.HTTPMethod = [NSString stringWithUTF8String:method];
        request.timeoutInterval = 60;
        if (body) {
            request.HTTPBody = [NSData dataWithBytes:body length:strlen(body)];
            [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
        }
        if (headers) {
            NSString *all = [NSString stringWithUTF8String:headers];
            for (NSString *line in [all componentsSeparatedByString:@"\n"]) {
                NSRange split = [line rangeOfString:@":"];
                if (split.location == NSNotFound)
                    continue;
                NSString *name = [[line substringToIndex:split.location]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                NSString *value = [[line substringFromIndex:split.location + 1]
                    stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
                if (name.length)
                    [request setValue:value forHTTPHeaderField:name];
            }
        }
        NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        config.timeoutIntervalForRequest = 60;
        config.HTTPCookieStorage = nil;
        GsStream *delegate = [GsStream new];
        delegate.data = [NSMutableData data];
        delegate.ctx = ctx;
        delegate.chunk = NULL;
        delegate.cancel = cancel;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                             delegate:delegate
                                                        delegateQueue:nil];
        delegate.task = [session dataTaskWithRequest:request];
        [delegate.task resume];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:61];
        while (!delegate.finished && deadline.timeIntervalSinceNow > 0) {
            if (cancel && cancel(ctx)) {
                [delegate.task cancel];
                delegate.failed = YES;
                break;
            }
            [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode
                                     beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        }
        if (!delegate.finished) {
            [delegate.task cancel];
            delegate.failed = YES;
        }
        [session finishTasksAndInvalidate];
        *status = (int)delegate.status;
        if (delegate.failed)
            return -1;
        char *copy = malloc(delegate.data.length + 1);
        if (!copy)
            return -1;
        if (delegate.data.length)
            memcpy(copy, delegate.data.bytes, delegate.data.length);
        copy[delegate.data.length] = 0;
        *out = copy;
        *out_len = delegate.data.length;
        return 0;
    }
}
