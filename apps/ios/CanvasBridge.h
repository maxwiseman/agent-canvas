#ifndef AGENT_CANVAS_BRIDGE_H
#define AGENT_CANVAS_BRIDGE_H
#include <stddef.h>
#include <stdint.h>

// All three calls and both byte copies must complete on the same thread.
uint8_t * _Nullable ac_reserve(size_t count);
const uint8_t * _Nullable ac_execute(void);
size_t ac_count(void);
#include <stdbool.h>
// The view is returned retained. Its companion handle is released separately.
// Event bytes are borrowed until the callback returns.
typedef void (*ACStageEvent)(uint64_t, const uint8_t * _Nonnull, size_t);
void * _Nonnull ac_stage_create(uint64_t id, ACStageEvent _Nonnull callback, void * _Nullable * _Nonnull handle);
void ac_stage_release(void * _Nonnull handle);
bool ac_stage_sync(void * _Nonnull handle, const char * _Nonnull state, const char * _Nullable doc);
void ac_stage_camera(void * _Nonnull handle, float width, float height, float x, float y, float zoom);
void ac_stage_touch(void * _Nonnull handle, uint8_t phase, float x, float y, float startX, float startY, uint32_t taps, bool stylus, bool extend);
bool ac_stage_image(void * _Nonnull handle, uint64_t layer, uint32_t width, uint32_t height, const uint8_t * _Nonnull rgba, size_t count);
void rune_ios_view_wake(void * _Nonnull view);
#endif
