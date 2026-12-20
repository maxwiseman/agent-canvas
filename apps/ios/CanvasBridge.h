#ifndef AGENT_CANVAS_BRIDGE_H
#define AGENT_CANVAS_BRIDGE_H
#include <stddef.h>
#include <stdint.h>

// All three calls and both byte copies must complete on the same thread.
uint8_t * _Nullable ac_reserve(size_t count);
const uint8_t * _Nullable ac_execute(void);
size_t ac_count(void);
#endif
