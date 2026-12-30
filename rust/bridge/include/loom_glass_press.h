#ifndef LOOM_GLASS_PRESS_H
#define LOOM_GLASS_PRESS_H

#include "loom_bridge.h"

typedef struct { double x, y; } LoomPressPoint;
typedef struct { double width, height; } LoomPressSize;
typedef struct { double x, y, width, height; } LoomPressRect;
typedef struct { double response, damping; } LoomPressSpring;
typedef struct {
    double target;
    LoomPressSpring spring;
    double startTime, startValue, startVelocity;
    bool direct;
    double quantum, endAge;
} LoomPressSpringValue;


typedef struct {
    LoomPressSpringValue scale;
    bool pressed;
    double pressTime, releaseTime, shownFrom, clockOrigin, pressLeak, releaseLeak;
    LoomPressPoint pointer, pressPoint;
    LoomPressSpringValue glowScale, glowOp, glowRise, bigOp, glowX, glowY;
    bool dragGlow, droppedOnRelease;
    LoomPressSpringValue pressedScaleSpring;
} LoomPressMotion;
typedef struct {
    LoomPressSpring spring;
    double pressedScale, target, period, distance, velocity;
} LoomPressTiming;
typedef struct {
    double pressedScale, glowLevel, bigGlowLevel, glowBaseSize, glowLimit, period;
    bool glowIsWhite, presentationLeaks, live;
} LoomPressDisplay;
typedef struct {
    double scale;
    LoomPressPoint center;
    double size, baseSize, limit;
    bool white;
    double opacity, bigOpacity;
    bool active;
} LoomPressState;
typedef struct { double scale, little, big, side; } LoomPressSizes;

LoomPressMotion loom_glass_press_initial(void);
LoomPressMotion loom_glass_press_begin(LoomPressMotion motion, LoomPressPoint point, double time, LoomPressTiming timing, double lead);
LoomPressMotion loom_glass_press_drag(LoomPressMotion motion, LoomPressPoint point, double time, double distance);
LoomPressMotion loom_glass_press_end(LoomPressMotion motion, LoomPressPoint point, double time, LoomPressTiming timing);
LoomPressState loom_glass_press_state(LoomPressMotion motion, double time, LoomPressDisplay display);
LoomPressSizes loom_glass_press_sizes(double width, double height);
LoomPressSize loom_glass_lens_source(LoomPressRect lens, double scale);

typedef struct { double scaleX, scaleY, tx, ty; } LoomGlassTouchStretch;

LoomGlassTouchStretch loom_glass_touch_stretch(double width, double height, double x, double y, double lift);

uint8_t loom_glass_segment_name(const uint8_t *_Nonnull bytes, size_t count);
LoomPressSize loom_glass_segment_control(const uint8_t *_Nonnull name, size_t length, const double *_Nullable advances, size_t count);

#endif
