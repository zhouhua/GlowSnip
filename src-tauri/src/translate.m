#import <Foundation/Foundation.h>
#include <stdlib.h>
#include <string.h>

@interface GsNoRedirect : NSObject <NSURLSessionTaskDelegate>
@end
@implementation GsNoRedirect
- (void)URLSession:(NSURLSession *)session
                          task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
                    newRequest:(NSURLRequest *)request
             completionHandler:(void (^)(NSURLRequest *_Nullable))completionHandler {
    (void)session;
    (void)task;
    (void)response;
    (void)request;
    completionHandler(nil);
}
@end

char *gs_http_post(const char *url, const char *body) {
    if (!url || !body)
        return NULL;
    @autoreleasepool {
        NSURL *parsed = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
        if (!parsed)
            return NULL;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:parsed];
        request.HTTPMethod = @"POST";
        request.HTTPBody = [NSData dataWithBytes:body length:strlen(body)];
        request.timeoutInterval = 15;
        [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
        NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        config.timeoutIntervalForRequest = 15;
        config.HTTPCookieStorage = nil;
        GsNoRedirect *delegate = [GsNoRedirect new];
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                             delegate:delegate
                                                        delegateQueue:nil];
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        __block NSData *data = nil;
        __block NSInteger status = 0;
        __block BOOL failed = NO;
        NSURLSessionDataTask *task = [session
            dataTaskWithRequest:request
              completionHandler:^(NSData *result, NSURLResponse *response, NSError *error) {
                if (error || ![response isKindOfClass:[NSHTTPURLResponse class]]) {
                    failed = YES;
                } else {
                    status = ((NSHTTPURLResponse *)response).statusCode;
                    data = result;
                }
                dispatch_semaphore_signal(done);
              }];
        [task resume];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 16 * NSEC_PER_SEC))) {
            failed = YES;
            [task cancel];
        }
        [session finishTasksAndInvalidate];
        if (failed || status < 200 || status > 299 || data.length == 0 || data.length > 200000)
            return NULL;
        char *out = malloc(data.length + 1);
        if (!out)
            return NULL;
        memcpy(out, data.bytes, data.length);
        out[data.length] = 0;
        return out;
    }
}
