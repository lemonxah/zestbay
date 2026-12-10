#include <lv2/core/lv2.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define SLOW_URI "urn:zestbay:test:slow"

typedef struct {
    const float *input;
    float *output;
    const float *busy_ms;
} Slow;

static LV2_Handle instantiate(const LV2_Descriptor *descriptor, double rate,
                              const char *bundle_path,
                              const LV2_Feature *const *features)
{
    (void)descriptor;
    (void)rate;
    (void)bundle_path;
    (void)features;
    return calloc(1, sizeof(Slow));
}

static void connect_port(LV2_Handle instance, uint32_t port, void *data)
{
    Slow *self = instance;
    switch (port) {
    case 0:
        self->input = data;
        break;
    case 1:
        self->output = data;
        break;
    case 2:
        self->busy_ms = data;
        break;
    default:
        break;
    }
}

static double now_ms(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000.0 + ts.tv_nsec / 1000000.0;
}

static void run(LV2_Handle instance, uint32_t frames)
{
    Slow *self = instance;
    if (self->input && self->output && self->input != self->output)
        memcpy(self->output, self->input, frames * sizeof(float));
    double busy = self->busy_ms ? *self->busy_ms : 0.0;
    if (busy > 0.0) {
        double until = now_ms() + busy;
        while (now_ms() < until) {
        }
    }
}

static void cleanup(LV2_Handle instance)
{
    free(instance);
}

static const LV2_Descriptor descriptor = {
    SLOW_URI, instantiate, connect_port, NULL, run, NULL, cleanup, NULL,
};

LV2_SYMBOL_EXPORT const LV2_Descriptor *lv2_descriptor(uint32_t index)
{
    return index == 0 ? &descriptor : NULL;
}
