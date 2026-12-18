// Synthetic screen geometry, no screen access or permission changes.
#import "../src-tauri/src/capture.m"
#include <assert.h>

int main(void) {
    const CGRect left = CGRectMake(-1600, -150, 1600, 900);
    const CGRect right = CGRectMake(0, 0, 1440, 900);
    const CGRect crossing = CGRectMake(-180, 50, 450, 210);
    Region r;
    assert(gs_window_region(crossing, left, 1600, 900, &r));
    assert(r.x == 1420 && r.y == 200 && r.w == 180 && r.h == 210);
    assert(gs_window_region(crossing, right, 2880, 1800, &r));
    assert(r.x == 0 && r.y == 100 && r.w == 540 && r.h == 420);
    assert(gs_window_region(CGRectMake(-1700, -300, 2000, 1200), left, 2400, 1350, &r));
    assert(r.x == 0 && r.y == 0 && r.w == 2400 && r.h == 1350);
    assert(!gs_window_region(right, left, 1600, 900, &r));
    assert(!gs_window_region(CGRectMake(-8, 20, 100, 200), left, 1600, 900, &r));
    return 0;
}
