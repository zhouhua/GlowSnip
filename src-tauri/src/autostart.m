#import <Foundation/Foundation.h>
#import <ServiceManagement/ServiceManagement.h>

int gs_autostart_set(int enable) {
    if (@available(macOS 13.0, *)) {
        SMAppService *service = [SMAppService mainAppService];
        NSError *error = nil;
        BOOL ok = enable ? [service registerAndReturnError:&error]
                         : [service unregisterAndReturnError:&error];
        return ok ? 0 : 1;
    }
    return 1;
}
