#include <lv2/core/lv2.h>
#include <stdlib.h>

#define LATE_URI "urn:zestbay:test:late"
#define SIZE 16384u

enum { IN_L, IN_R, OUT_L, OUT_R, DELAY, LATENCY, PORTS };

typedef struct {
    float *port[PORTS];
    float history[2][SIZE];
    uint32_t at;
} Late;

static LV2_Handle instantiate(const LV2_Descriptor *descriptor, double rate,
                              const char *bundle_path,
                              const LV2_Feature *const *features)
{
    (void)descriptor;
    (void)rate;
    (void)bundle_path;
    (void)features;
    return calloc(1, sizeof(Late));
}

static void connect_port(LV2_Handle instance, uint32_t port, void *data)
{
    Late *self = instance;
    if (port < PORTS)
        self->port[port] = data;
}

static void run(LV2_Handle instance, uint32_t frames)
{
    Late *self = instance;
    uint32_t delay = self->port[DELAY] ? (uint32_t)*self->port[DELAY] : 0;
    for (int ch = 0; ch < 2; ch++) {
        const float *in = self->port[ch];
        float *out = self->port[OUT_L + ch];
        for (uint32_t i = 0; in && out && i < frames; i++) {
            uint32_t at = self->at + i;
            self->history[ch][at % SIZE] = in[i];
            out[i] = -self->history[ch][(at - delay) % SIZE];
        }
    }
    self->at += frames;
    if (self->port[LATENCY])
        *self->port[LATENCY] = (float)delay;
}

static void cleanup(LV2_Handle instance)
{
    free(instance);
}

static const LV2_Descriptor descriptor = {
    LATE_URI, instantiate, connect_port, NULL, run, NULL, cleanup, NULL,
};

LV2_SYMBOL_EXPORT const LV2_Descriptor *lv2_descriptor(uint32_t index)
{
    return index == 0 ? &descriptor : NULL;
}
