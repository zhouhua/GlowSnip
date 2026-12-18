#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum : uint8_t {
    MPGScreenRecording = 0,
#ifdef MPG_ACCESSIBILITY
    MPGAccessibility = 1,
#endif
} MPGPermission;

typedef enum : int32_t {
    MPGWrongThread = -2,
    MPGOpenFailed = -1,
    MPGUnsupported = 0,
    MPGRequired = 1,
    MPGGuiding = 2,
    MPGGranted = 3,
} MPGState;

// Call on the AppKit main thread. Only MPGOpenSettings can open system UI.
MPGState MPGReadStatus(MPGPermission permission);
MPGState MPGOpenSettings(MPGPermission permission);
MPGState MPGDismiss(MPGPermission permission);

#ifdef __cplusplus
}
#endif
