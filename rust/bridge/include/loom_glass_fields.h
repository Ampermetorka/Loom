#ifndef LOOM_GLASS_FIELDS_H
#define LOOM_GLASS_FIELDS_H

#include "loom_bridge.h"

typedef struct { double x, y, width, height; } LoomGlassFieldRect;
typedef struct { size_t width, height; double zero, one; } LoomGlassFieldPlan;
typedef struct { LoomGlassFieldRect rect; double clamp; } LoomGlassFieldLayout;
typedef struct { LoomGlassFieldRect rect; double width, height; } LoomGlassFieldMember;
typedef struct { size_t width, height, from, into; float parameters[4]; } LoomGlassFieldPart;
typedef struct { size_t width, height; double depth; float sigma, stride; } LoomGlassGroupFieldPlan;
typedef struct {
    int64_t jump;
    float parameters[3];
    uint8_t kind, source, target;
    uint16_t halves[3];
} LoomGlassFieldStage;

typedef struct { bool enabled, recycle, hostChanged; } LoomGlassGroupUpdate;
LoomGlassGroupUpdate loom_glass_group_update(double existing, bool present, double spacing, bool factory, bool host);

LoomGlassFieldRect loom_glass_image_rect(LoomGlassFieldRect box, bool dark);
LoomGlassFieldRect loom_glass_group_image_rect(LoomGlassFieldRect box, double side, double spacing, bool dark);
LoomGlassFieldPlan loom_glass_field_plan(double width, double height, double scale, double side, bool dark);
bool loom_glass_fillable(const uint64_t *_Nonnull words, size_t count, double scale);
bool loom_glass_field_buildable(const uint64_t *_Nonnull words, size_t count, int64_t width, int64_t height, double scale);
LoomBridgeAnswer loom_glass_field_schedule(const uint64_t *_Nonnull words, size_t count, int64_t width, int64_t height,
                                          LoomGlassFieldStage *_Nullable stages, size_t length);
LoomGlassFieldLayout loom_glass_field_layout(const LoomGlassFieldRect *_Nonnull boxes, size_t count,
                                            double spacing, bool dark, LoomGlassFieldRect *_Nonnull rects, size_t length);
LoomGlassGroupFieldPlan loom_glass_group_field_plan(const LoomGlassFieldMember *_Nonnull members, size_t count, LoomGlassFieldRect rect,
                                                   double smoothness, double clamp, double scale, double blur,
                                                   LoomGlassFieldPart *_Nonnull parts, size_t length);

#endif
