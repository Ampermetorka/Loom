#ifndef LOOM_NAVIGATION_H
#define LOOM_NAVIGATION_H
#include "loom_scroll.h"

typedef struct { double width, exitX, leading, trailing, depth; } LoomStageInput;
typedef struct { double keep, inset; bool full; } LoomRouteInput;
typedef struct { double distance, velocity, time; bool back, moved; } LoomSwipeSample;
double loom_route_width(LoomStageInput stage);
double loom_route_duration(LoomStageInput stage, double base);
double loom_route_x(double x, double width, double container, bool rtl);
bool loom_swipe_begins(double x, double y);
double loom_swipe_delta(double x, bool inverted, bool rtl);
LoomSwipeSample loom_swipe_track(LoomSwipeSample state, double delta, double now);
typedef struct { LoomControlRect frame; double offset; uint32_t node, ordinal; bool found; } LoomRevealLocation;
LoomRevealLocation loom_reveal_location(uint64_t page, const uint8_t *_Nullable id, size_t count, uint32_t scroll);
bool loom_reveal_ready(uint64_t page, const uint8_t *_Nullable id, size_t count);
uint8_t loom_reveal_pending(bool minimal, bool same, bool matching, bool waiting, uint8_t answer);
bool loom_reveal_due(bool minimal, bool waiting);
double loom_reveal_center(double viewport, double top, double bottom, double content, double scale, double row, double height);
typedef struct { double top, bottom, x, y; bool horizontal, hold, grid; } LoomDragInput;
bool loom_reorder_spring(LoomDragInput drag, bool followed);
intptr_t loom_reorder_offset(intptr_t index, intptr_t delta, intptr_t low, intptr_t high);
bool loom_reorder_lift(LoomDragInput drag, double x, double y);
bool loom_reorder_hold(LoomDragInput drag, double x, double y);
LoomControlRect loom_reorder_position(LoomDragInput drag, double x, double y, double ox, double oy, double cx, double cy, double start);
double loom_reorder_scroll(LoomDragInput drag, double x, double y, LoomControlRect frame);
typedef struct { double from, to, duration, offset; bool accepted, run, stop; } LoomStageUpdate;
typedef struct { double travel; uint64_t turn; bool slide, stop; } LoomHeaderDeparture;
LoomStageUpdate loom_nav_slide(double model, double target, bool layer, bool running, double shown, double duration, bool animated);
LoomStageUpdate loom_nav_fade(float model, float target, bool layer, bool running, double shown, double duration, bool animated);
bool loom_nav_header_keep(uint64_t id);
LoomHeaderDeparture loom_nav_header_departure(uint64_t id, double top, double height, bool animated, double duration, bool layer);
bool loom_nav_header_done(uint64_t id, uint64_t turn);

typedef struct { size_t select, insert, remove; } LoomSectionSelection;
typedef struct { bool replace, animate, abort, remove; } LoomStackDecision;
typedef struct { bool animated, clears, shows_default, immediate, always, primary, main, requested; uint8_t style; } LoomStackPush;
typedef struct { uint64_t show, drop_after; uint8_t style, release; bool empty_back; } LoomStackOutcome;
typedef struct { bool current, left; uint8_t departure; } LoomStackFinish;
typedef struct { LoomStageInput stage; LoomRouteInput incoming, outgoing; double base, section, shift, from, finger; bool push, attached; } LoomStackChange;
typedef struct { uint64_t turn; double incoming_from, incoming_to, outgoing_from, outgoing_to, duration, fade_duration; float incoming_backdrop, outgoing_backdrop, alpha; bool fades_incoming, parks_first; } LoomStackPlan;
typedef struct { double active, previous, travelled, active_rest, previous_rest; float opacity; bool covers; } LoomStackSwipe;
void loom_stack_free(uint64_t stack);
size_t loom_stack_read(uint64_t stack, uint64_t *_Nullable out, size_t capacity);
void loom_stack_insert(uint64_t stack, uint64_t screen, intptr_t index);
LoomStackOutcome loom_stack_remove(uint64_t stack, uint64_t screen, uint64_t root, bool up_next);
LoomStackOutcome loom_stack_keep(uint64_t stack, size_t count);
LoomStackOutcome loom_stack_push(uint64_t stack, uint64_t screen, uint64_t root, LoomStackPush push);
LoomStackOutcome loom_stack_back(uint64_t stack, uint8_t style, uint64_t default_empty, bool animated, bool main, bool always, bool forced);
void loom_stack_lock(uint64_t stack, bool locked);
LoomStackPlan loom_stack_plan(uint64_t stack, uint64_t screen, LoomStackChange input);
LoomStackFinish loom_stack_finish(uint64_t stack, uint64_t turn, bool animated, bool keeps, bool previous_keeps);
void loom_stack_unlock(uint64_t stack, uint64_t turn);
LoomStackSwipe loom_stack_swipe(LoomStageInput stage, LoomRouteInput active, LoomRouteInput previous, double shift, double delta);
LoomStackDecision loom_nav_change(bool attached, bool motion, bool push, bool swiping, bool remove, double inset);
intptr_t loom_nav_target(bool close, bool empty, intptr_t index, bool specified, intptr_t depth, bool locked, bool atRoot);
LoomSectionSelection loom_nav_section(size_t count, size_t selected, size_t index);
typedef struct { bool consumes, forwards, pops; } LoomKeyRoute;
typedef struct { LoomControlRect rect; double offset, keep; } LoomPagePlacement;
typedef struct { double width, height, host, inset, overflow, left, top, right, bottom, requested, reserve, bar; bool behind, absorbs, full, resize, show, swipe, update, tied; } LoomPageLayoutInput;
typedef struct { double leading, trailing, headerX, width; } LoomHeaderColumns;
typedef struct { double distance, velocity, time; uint8_t phase; bool back; } LoomSwipeUpdate;
LoomKeyRoute loom_nav_key(bool locked, bool covered, intptr_t depth);
LoomPagePlacement loom_nav_frame(LoomPageLayoutInput input);
LoomControlRect loom_nav_initial(LoomControlRect frame, double left, double top);
LoomHeaderColumns loom_nav_columns(double width, double leading, double trailing, double keep, bool rtl, double own, double host, bool reserved, bool hosted);
LoomSwipeUpdate loom_nav_advance(LoomSwipeSample sample, uint8_t phase, uint64_t event, double x, double y, double time, bool inverted, bool rtl, double width, bool flings);
uint8_t loom_nav_swipe(bool back, uint8_t phase, uint8_t previous, bool answer);
bool loom_nav_backward(double delta, double time);
bool loom_nav_moved(uint8_t phase);
double loom_nav_settle(LoomSwipeSample sample, uint8_t phase, double distance);
uint8_t loom_nav_end(LoomSwipeSample sample, uint8_t phase, double width, double time, bool cancelled, bool flings);
#define LOOM_NAV_FRAME_KEEP 0
#define LOOM_NAV_FRAME_ANIMATE 2
#define LOOM_NAV_FRAME_SLIDE 1
#define LOOM_NAV_FRAME_GROW 2
uint8_t loom_nav_step(LoomControlRect current, LoomControlRect target, bool animated, bool layer);
uint8_t loom_nav_resize(double y, LoomControlRect shown, double placedY, LoomControlRect placed);
typedef struct { double reserved, bottom, top, overflow; } LoomHeaderStep;
LoomHeaderStep loom_nav_header(double reserved, double bottom, double height, double realHeight);
bool loom_nav_moves(double width, double height);
typedef struct { intptr_t low, high; } LoomRowRange;
typedef struct { intptr_t index; double x, y; } LoomRowHit;
LoomRowRange loom_row_range(intptr_t index, intptr_t count, intptr_t reach, intptr_t first, const uint8_t *_Nonnull rows, size_t n, bool lazy, const size_t *_Nonnull headers, size_t h);
LoomRowHit loom_row_target(double x, double y, double mirror, double leading, double top, bool horizontal, bool grid, bool lazy, intptr_t hole, const LoomControlRect *_Nonnull slots, size_t n);
intptr_t loom_next_row(intptr_t index, intptr_t hole, intptr_t low, intptr_t high, bool lazy);
uint8_t loom_row_fate(bool busy, bool current, uint8_t phase);
bool loom_row_emit(bool emit, intptr_t from, intptr_t to, bool current);
LoomControlRect loom_lift_shift(double x, double y, double dx, double dy);
LoomControlRect loom_lift_extent(const LoomControlRect *_Nonnull slots, size_t n);
typedef struct { double duration, fade, span, opacity, scale; bool zoom; } LoomFlightDropLook;
LoomFlightDropLook loom_flight_drop(double scale, double duration, double fade, bool spring, double elapsed);
bool loom_flight_visible(LoomControlRect frame);
double loom_flight_wait(double timeout);
double loom_flight_end(double since, double hold, double timeout);
bool loom_flight_poll(bool empty, bool polling);
bool loom_flight_due(double now, double until);
bool loom_flight_snapshot(bool snapshot, bool picture);
bool loom_flight_same(bool id, bool window);
bool loom_flight_mask(double radius);
bool loom_flight_release(bool overlay, bool animation);
bool loom_row_group(uint8_t row, uint8_t parent, bool handler);
bool loom_row_descend(uint8_t kind);
bool loom_row_horizontal(uint8_t kind);
LoomControlRect loom_row_slot(LoomControlRect slot, LoomControlRect frame, double mirror);
LoomControlRect loom_row_empty(LoomControlRect slot, double end, bool horizontal);
typedef struct { bool active, landing, dropRow, moved; uint8_t drag, release, cancel; } LoomRowState;
LoomControlRect loom_row_content(uint64_t page, uint32_t instance, LoomPageSlide slide);
bool loom_row_gap(bool animated, LoomControlRect oldFrame, LoomControlRect newFrame);
bool loom_row_timer(bool current, uint8_t phase);
LoomRowState loom_row_state(uint8_t phase, intptr_t from, intptr_t hole);
bool loom_row_grid(bool lazy, bool grid, size_t count);
bool loom_row_current(bool parent, intptr_t index, intptr_t hole, bool order, bool root);
double loom_row_start(bool horizontal, LoomControlRect frame, double x, double y);
double loom_row_corner(double radius, double width, double height);

#endif
