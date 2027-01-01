// C interface between the Rust app and the iOS project.
#ifndef UXIDE_H
#define UXIDE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Starts the app (runs the function marked `#[uxide::main]`) and returns
// its root `UIViewController *`, owned by the caller (+1 retain count). The
// controller keeps itself up to date. Returns NULL if called off the main
// thread. Call once.
void *uxide_main(void);

// Hands a message of a server, or what the user has said to a call, to the
// function marked `#[uxide::wake]`. `done` gets the answer, on the main thread.
void uxide_wake(const char *message, void *context, void (*done)(void *context, const char *answer));

// The frames of modules/video. `found` gets the count, width, height and rotation
// of the newest frame of a feed, if it is another one than `count`.
bool uxide_video_newer(uint32_t feed, uint32_t count, uint32_t *found);
bool uxide_video_write(uint32_t feed, uint32_t width, uint32_t height, uint8_t *y, size_t y_row, uint8_t *uv, size_t uv_row);
void uxide_video_taken(bool is_screen, uint32_t width, uint32_t height, int64_t microseconds, const uint8_t *y, size_t y_row, const uint8_t *uv, size_t uv_row);

#endif
