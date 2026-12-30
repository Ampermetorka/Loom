#ifndef LOOM_SPLIT_H
#define LOOM_SPLIT_H
#include "loom_scroll.h"

#define LOOM_SPLIT_NOTICE 1u
#define LOOM_SPLIT_LAYOUT 2u
#define LOOM_SPLIT_RUN 3u
#define LOOM_SPLIT_REST 4u
#define LOOM_SPLIT_BEGIN_RESIZE 5u
#define LOOM_SPLIT_END_RESIZE 6u
#define LOOM_SPLIT_OWN 7u
#define LOOM_SPLIT_WILL_APPEAR 8u
#define LOOM_SPLIT_DID_APPEAR 9u
#define LOOM_SPLIT_WILL_DISAPPEAR 10u
#define LOOM_SPLIT_DID_DISAPPEAR 11u
#define LOOM_SPLIT_UNMOUNT 12u
#define LOOM_SPLIT_RAISE 13u
#define LOOM_SPLIT_RESUME 14u
#define LOOM_SPLIT_SHIFT 15u
#define LOOM_SPLIT_HOST 16u
#define LOOM_SPLIT_SLOT 17u
#define LOOM_SPLIT_OVERLAY 18u
#define LOOM_SPLIT_DOCK 19u
#define LOOM_SPLIT_DRAW 20u
#define LOOM_SPLIT_PLACE 21u
#define LOOM_SPLIT_PLACE_DOCK 22u
#define LOOM_SPLIT_HOLD 23u
#define LOOM_SPLIT_MOUNT 24u
#define LOOM_SPLIT_CURSOR 25u
#define LOOM_SPLIT_RESIZE 26u
#define LOOM_SPLIT_FOLD 27u
#define LOOM_SPLIT_RELEASE 28u
#define LOOM_SPLIT_FORGET 29u

#define LOOM_SPLIT_ASK_LOOK 0u
#define LOOM_SPLIT_ASK_INSERT 1u
#define LOOM_SPLIT_ASK_REMOVE 2u
#define LOOM_SPLIT_ASK_FIX 3u
#define LOOM_SPLIT_ASK_PROPORTION 4u
#define LOOM_SPLIT_ASK_ACCESSORY 5u
#define LOOM_SPLIT_ASK_MODE 6u
#define LOOM_SPLIT_ASK_RANGE 7u
#define LOOM_SPLIT_ASK_FOLD 8u
#define LOOM_SPLIT_ASK_SLIDE 9u
#define LOOM_SPLIT_ASK_BEGIN_SLIDE 10u
#define LOOM_SPLIT_ASK_FOLLOW_WIDTH 11u
#define LOOM_SPLIT_ASK_FOLLOW_PANES 12u
#define LOOM_SPLIT_ASK_ARRANGE 13u
#define LOOM_SPLIT_ASK_DOCK 14u
#define LOOM_SPLIT_ASK_DRAW 15u
#define LOOM_SPLIT_ASK_STEP 16u
#define LOOM_SPLIT_ASK_DRAG 17u
#define LOOM_SPLIT_ASK_RELEASE 18u
#define LOOM_SPLIT_ASK_REQUEST 19u
#define LOOM_SPLIT_ASK_RESUME 20u

typedef struct { double width, height, now; bool folds, changes, hides_list, list_trails, right_to_left, resizes, reduces_motion, has_window, is_shown, awaits_layout, has_owner; } LoomSplitHost;
typedef struct { double top, leading, bottom, trailing; bool is_live; } LoomSplitInsets;
typedef struct { double width, content_minimum; bool animated, floats, is_pop; } LoomSplitRequest;
typedef struct { bool is_covered, has_current, sees_current; } LoomSplitDocked;
typedef struct {
    LoomControlRect frame;
    LoomSplitInsets insets;
    LoomSplitRequest request;
    double min, max, collapsed_width;
    int64_t mode;
    size_t index;
    uint64_t pane;
    LoomSplitDocked docked;
    uint32_t kind;
    bool animated, is_on;
} LoomSplitAsk;
typedef struct {
    LoomControlRect frame;
    double leading, trailing;
    uint64_t pane;
    uint32_t kind;
    bool animated, is_on, leaves, silent, is_current, empties, changed, has_handle, has_backdrop, docks;
} LoomSplitAct;
typedef struct {
    LoomControlRect handle, slot, backdrop;
    double fixed_width, corner, resize_x, resize_y;
    size_t fixed_count, act_count;
    uint64_t current, docked;
    int64_t mode;
    bool is_automatic, is_folding, is_animating, has_handle, has_slot, has_backdrop, list_on_right;
} LoomSplitPlan;

LoomBridgeAnswer loom_split_new(void);
void loom_split_tokens(uint64_t id, const uint8_t *_Nonnull names, size_t length, const size_t *_Nonnull sizes, const double *_Nonnull values, size_t count);
LoomSplitPlan loom_split_tell(uint64_t id, LoomSplitHost host, LoomSplitAsk ask, const LoomSplitInsets *_Nonnull panes, size_t count);
bool loom_split_acts(uint64_t id, LoomSplitAct *_Nonnull acts, size_t count);
bool loom_split_can_show(uint64_t id, double width, double minimum);

#endif
