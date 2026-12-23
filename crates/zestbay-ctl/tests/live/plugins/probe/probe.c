#include <lv2/core/lv2.h>
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#define SOURCE_URI "urn:zestbay:test:source"
#define CHECK_URI "urn:zestbay:test:check"
#define TONE_HZ 997.0
#define LEVEL 0.25
#define FLOOR 1e-3
#define TOLERANCE 1e-3
#define CHANNELS 2
#define COUNT_WRAP 0x1000000u
#define REPORT_MAGIC 0x5a42505242453031ull

enum {
    MAGIC,
    KIND,
    RATE,
    CYCLES,
    FRAMES,
    GOOD,
    SILENT,
    EVENTS,
    ARMED,
    CHANGES,
    LAST_VALUE,
    REGRESSIONS,
    LATE,
    MAX_GAP_NS,
    LAST_BLOCK,
    BREAKS,
    LOST,
    REPEATED,
    ZEROED,
    SPEED,
    BEAT,
    FIELDS
};

enum {
    PORT_IN_L,
    PORT_IN_R,
    PORT_PROBE,
    PORT_IN_COUNT,
    PORT_OUT_L,
    PORT_OUT_R,
    PORT_OUT_COUNT,
    PORTS
};

enum { SOURCE_SPEED = 3, SOURCE_BEAT = 4 };

enum { KIND_SOURCE = 1, KIND_CHECK = 2 };

typedef struct {
    uint64_t fallback[FIELDS];
    uint64_t *report;
    int kind;
    double rate;
    double step;
    double phase;
    double twice_cos;
    double sin_squared;
    double x1[CHANNELS];
    double x2[CHANNELS];
    uint64_t run[CHANNELS];
    int armed[CHANNELS];
    uint64_t arm_after;
    float *port[PORTS];
    uint32_t counter;
    uint32_t last_count;
    uint64_t zero_run;
    int has_count;
    float last_probe;
    int has_probe;
    double last_time;
    uint32_t last_frames;
} Probe;

static uint64_t *open_report(Probe *self)
{
    static unsigned counter;
    const char *dir = getenv("ZESTBAY_PROBE_DIR");
    if (!dir || !*dir)
        return self->fallback;
    char path[4096];
    snprintf(path, sizeof path, "%s/%s-%d-%u.report", dir,
             self->kind == KIND_SOURCE ? "source" : "check", (int)getpid(), counter++);
    int fd = open(path, O_CREAT | O_RDWR | O_TRUNC, 0600);
    if (fd < 0)
        return self->fallback;
    if (ftruncate(fd, sizeof self->fallback) != 0) {
        close(fd);
        return self->fallback;
    }
    void *map = mmap(NULL, sizeof self->fallback, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (map == MAP_FAILED)
        return self->fallback;
    memset(map, 0, sizeof self->fallback);
    return map;
}

static LV2_Handle instantiate_kind(int kind, double rate)
{
    Probe *self = calloc(1, sizeof(Probe));
    if (!self)
        return NULL;
    self->kind = kind;
    self->rate = rate;
    self->step = 2.0 * M_PI * TONE_HZ / rate;
    self->twice_cos = 2.0 * cos(self->step);
    self->sin_squared = sin(self->step) * sin(self->step);
    self->arm_after = (uint64_t)(rate / 4.0);
    self->report = open_report(self);
    self->report[KIND] = (uint64_t)kind;
    self->report[RATE] = (uint64_t)rate;
    self->report[MAGIC] = REPORT_MAGIC;
    return self;
}

static LV2_Handle instantiate_source(const LV2_Descriptor *descriptor, double rate,
                                     const char *bundle_path,
                                     const LV2_Feature *const *features)
{
    (void)descriptor;
    (void)bundle_path;
    (void)features;
    return instantiate_kind(KIND_SOURCE, rate);
}

static LV2_Handle instantiate_check(const LV2_Descriptor *descriptor, double rate,
                                    const char *bundle_path,
                                    const LV2_Feature *const *features)
{
    (void)descriptor;
    (void)bundle_path;
    (void)features;
    return instantiate_kind(KIND_CHECK, rate);
}

static void connect_port(LV2_Handle instance, uint32_t port, void *data)
{
    Probe *self = instance;
    if (port < PORTS)
        self->port[port] = data;
}

static void clock_in(Probe *self, uint32_t frames)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    double now = ts.tv_sec + ts.tv_nsec / 1e9;
    if (self->last_time > 0.0) {
        double gap = now - self->last_time;
        double expected = (frames > self->last_frames ? frames : self->last_frames) / self->rate;
        uint64_t gap_ns = (uint64_t)(gap * 1e9);
        if (gap > expected * 1.5 + 0.0002)
            self->report[LATE]++;
        if (gap_ns > self->report[MAX_GAP_NS])
            self->report[MAX_GAP_NS] = gap_ns;
    }
    self->last_time = now;
    self->last_frames = frames;
    self->report[CYCLES]++;
    self->report[FRAMES] += frames;
    self->report[LAST_BLOCK] = frames;
}

static void run_source(LV2_Handle instance, uint32_t frames)
{
    Probe *self = instance;
    clock_in(self, frames);
    if (self->port[SOURCE_SPEED] && self->port[SOURCE_BEAT]) {
        double speed = *self->port[SOURCE_SPEED];
        double beat = *self->port[SOURCE_BEAT];
        memcpy(&self->report[SPEED], &speed, sizeof speed);
        memcpy(&self->report[BEAT], &beat, sizeof beat);
    }
    for (uint32_t i = 0; i < frames; i++) {
        float sample = (float)(LEVEL * sin(self->phase));
        self->phase += self->step;
        if (self->phase >= 2.0 * M_PI)
            self->phase -= 2.0 * M_PI;
        for (int ch = 0; ch < CHANNELS; ch++)
            if (self->port[ch])
                self->port[ch][i] = sample;
        self->counter = self->counter + 1 >= COUNT_WRAP ? 1 : self->counter + 1;
        if (self->port[CHANNELS])
            self->port[CHANNELS][i] = (float)self->counter;
    }
}

static void lose_lock(Probe *self, int ch)
{
    if (self->armed[ch]) {
        self->armed[ch] = 0;
        self->report[EVENTS]++;
    }
    self->run[ch] = 0;
}

static void check_count(Probe *self, const float *in, uint32_t frames)
{
    uint64_t breaks = 0;
    uint64_t lost = 0;
    uint64_t repeated = 0;
    uint64_t zeroed = 0;
    for (uint32_t i = 0; i < frames; i++) {
        uint32_t value = (uint32_t)in[i];
        if (value == 0) {
            if (self->has_count) {
                self->zero_run++;
                zeroed++;
            }
            continue;
        }
        if (self->has_count) {
            uint32_t span = (value + COUNT_WRAP - 1 - self->last_count) % (COUNT_WRAP - 1);
            if (span != 1 || self->zero_run) {
                breaks++;
                if (span == 0 || span > (COUNT_WRAP - 1) / 2)
                    repeated += span == 0 ? 1 : (COUNT_WRAP - 1) - span + 1;
                else
                    lost += span - 1;
            }
        }
        self->zero_run = 0;
        self->last_count = value;
        self->has_count = 1;
    }
    self->report[BREAKS] += breaks;
    self->report[LOST] += lost;
    self->report[REPEATED] += repeated;
    self->report[ZEROED] += zeroed;
}

static void pass(const float *in, float *out, uint32_t frames)
{
    if (in && out && in != out)
        memmove(out, in, frames * sizeof(float));
}

static void run_check(LV2_Handle instance, uint32_t frames)
{
    Probe *self = instance;
    clock_in(self, frames);
    if (self->port[PORT_IN_COUNT])
        check_count(self, self->port[PORT_IN_COUNT], frames);
    if (self->port[PORT_PROBE]) {
        float value = *self->port[PORT_PROBE];
        if (!self->has_probe || value != self->last_probe) {
            if (self->has_probe) {
                self->report[CHANGES]++;
                if (value < self->last_probe)
                    self->report[REGRESSIONS]++;
            }
            double wide = value;
            memcpy(&self->report[LAST_VALUE], &wide, sizeof wide);
            self->last_probe = value;
            self->has_probe = 1;
        }
    }
    uint64_t good = 0;
    uint64_t silent = 0;
    for (int ch = 0; ch < CHANNELS; ch++) {
        const float *in = self->port[ch];
        if (!in)
            continue;
        double x1 = self->x1[ch];
        double x2 = self->x2[ch];
        for (uint32_t i = 0; i < frames; i++) {
            double x = in[i];
            double residual = x - self->twice_cos * x1 + x2;
            double level = (x * x + x1 * x1 - self->twice_cos * x * x1) / self->sin_squared;
            if (level < FLOOR * FLOOR) {
                silent++;
                lose_lock(self, ch);
            } else if (residual * residual <= TOLERANCE * TOLERANCE * level) {
                self->run[ch]++;
                if (!self->armed[ch] && self->run[ch] >= self->arm_after)
                    self->armed[ch] = 1;
                if (self->armed[ch])
                    good++;
            } else {
                lose_lock(self, ch);
            }
            x2 = x1;
            x1 = x;
        }
        self->x1[ch] = x1;
        self->x2[ch] = x2;
    }
    self->report[GOOD] += good;
    self->report[SILENT] += silent;
    self->report[ARMED] = (uint64_t)(self->armed[0] + self->armed[1]);
    pass(self->port[PORT_IN_L], self->port[PORT_OUT_L], frames);
    pass(self->port[PORT_IN_R], self->port[PORT_OUT_R], frames);
    pass(self->port[PORT_IN_COUNT], self->port[PORT_OUT_COUNT], frames);
}

static void cleanup(LV2_Handle instance)
{
    Probe *self = instance;
    if (self->report != self->fallback)
        munmap(self->report, sizeof self->fallback);
    free(self);
}

static const LV2_Descriptor source = {
    SOURCE_URI, instantiate_source, connect_port, NULL, run_source, NULL, cleanup, NULL,
};

static const LV2_Descriptor check = {
    CHECK_URI, instantiate_check, connect_port, NULL, run_check, NULL, cleanup, NULL,
};

LV2_SYMBOL_EXPORT const LV2_Descriptor *lv2_descriptor(uint32_t index)
{
    switch (index) {
    case 0:
        return &source;
    case 1:
        return &check;
    default:
        return NULL;
    }
}
