#include "dsp.h"

typedef struct {
    void *port[PTT_N];
    double rate;
    float gain;
    uint32_t tail;
    bool armed;
} PushToTalk;

static LV2_Handle instantiate(const LV2_Descriptor *d, double rate, const char *path,
                              const LV2_Feature *const *features) {
    (void)d, (void)path, (void)features;
    PushToTalk *p = calloc(1, sizeof(PushToTalk));
    if (p)
        p->rate = rate;
    return p;
}

static void connect(LV2_Handle h, uint32_t port, void *data) {
    if (port < PTT_N)
        ((PushToTalk *)h)->port[port] = data;
}

static void activate(LV2_Handle h) {
    PushToTalk *p = h;
    p->gain = 0;
    p->tail = 0;
    p->armed = false;
}

static void run(LV2_Handle h, uint32_t n) {
    PushToTalk *p = h;
    const float *in_l = p->port[PTT_IN_L], *in_r = p->port[PTT_IN_R];
    float *out_l = p->port[PTT_OUT_L], *out_r = p->port[PTT_OUT_R];
    if (!in_l || !in_r || !out_l || !out_r)
        return;

    bool held = ctl(p->port[PTT_TALK], 0) > 0.5f;
    bool to_mute = ctl(p->port[PTT_MUTE], 0) > 0.5f;
    float fade = fmaxf(ctl(p->port[PTT_FADE], 10), 1.0f);
    float step = 1.0f / (fade * 0.001f * (float)p->rate);
    if (!held)
        p->armed = true;

    bool open = to_mute ? !held : held && p->armed;
    if (to_mute)
        p->tail = 0;
    else if (open)
        p->tail = (uint32_t)(fmaxf(ctl(p->port[PTT_TAIL], 150), 0) * 0.001f * (float)p->rate);

    bool live = false;
    for (uint32_t i = 0; i < n; i++) {
        bool pass = open;
        if (!open && p->tail > 0) {
            p->tail--;
            pass = true;
        }
        p->gain = clampf(p->gain + (pass ? step : -step), 0.0f, 1.0f);
        live = live || p->gain > 0.0f;
        out_l[i] = in_l[i] * p->gain;
        out_r[i] = in_r[i] * p->gain;
    }
    if (p->port[PTT_LIVE])
        *(float *)p->port[PTT_LIVE] = live ? 1.0f : 0.0f;
}

static void cleanup(LV2_Handle h) { free(h); }

ZESTINS_DESCRIPTOR(zestins_push_to_talk, "push-to-talk", instantiate, connect, activate, run,
                   cleanup);
