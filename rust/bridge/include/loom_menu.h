#ifndef LOOM_MENU_H
#define LOOM_MENU_H
#include "loom_scroll.h"

typedef struct {
    bool hover, consumeOutside, blocksParent, windowKeyboard, inMenu, sidePanel, parentEvent, routed, expanded, inExpanded, top;
    double moved, held;
} LoomMenuContext;
typedef struct { uint32_t action; bool swallow, interacted, consumeToken; } LoomMenuRoute;
typedef struct { double width, height; bool scrolls; } LoomMenuDimensions;
typedef struct { uint64_t state; double time; intptr_t selected, hovered, parent; bool submenus, rtl, command, repeated, shortcut, enter; } LoomMenuKey;
typedef struct { LoomBridgeAnswer state; intptr_t row; uint8_t code; } LoomMenuAction;
LoomMenuAction loom_menu_press(LoomMenuKey key, const uint8_t *_Nonnull text, size_t size, const uint32_t *_Nonnull lengths, size_t count);
LoomMenuRoute loom_menu_route(uint32_t event, LoomMenuContext context, bool interacted);
uint32_t loom_menu_monitor(bool same, bool drag, bool up);
uint32_t loom_menu_activate(uint8_t flags, bool mouse);
LoomMenuDimensions loom_menu_size(double width, double height, double minWidth, double maxHeight, double screenWidth, double screenHeight, const double *_Nonnull limits, size_t count);
typedef struct { LoomControlRect shapeRect, backdropRect, effectRect, hostRect, contentRect, hairlineRect; } LoomMenuPanelLayout;
typedef struct { bool testContent, siblings; } LoomMenuPanelHit;
LoomMenuPanelLayout loom_menu_layout(LoomControlRect bounds, LoomControlRect body, LoomControlRect collapsed, bool clip, bool host);
double loom_menu_corner(double radius, LoomControlRect rect);
LoomMenuPanelHit loom_menu_hit(LoomControlRect point, LoomControlRect body, LoomControlRect backdrop, bool glass);
LoomControlRect loom_menu_surface_size(LoomControlRect size);
LoomControlRect loom_menu_panel_frame(LoomControlRect size);
LoomControlRect loom_menu_panel_content(LoomControlRect frame, LoomControlRect size, double extra, bool flipped);
LoomControlRect loom_menu_host_frame(const LoomControlRect *_Nonnull frames, size_t count);
double loom_menu_fit(double at, double length, double limit, double margin);
typedef struct {
    LoomControlRect shown, row, button, source, parent, owner, screen;
    double x, y, pointerX, pointerY, width, height, rowWidth, rowHeight, panelWidth, panelHeight, extra;
    intptr_t event;
    bool numbered, bottom, stays, inside, full, rtl, outer;
} LoomMenuPlace;
typedef struct { LoomControlRect frame, panel; double x, y, panelX, panelY, cursorX, cursorY; } LoomMenuPlaced;
LoomMenuPlaced loom_menu_place(LoomMenuPlace place);
LoomControlRect loom_menu_origin(LoomControlRect anchor, LoomControlRect bounds, LoomControlRect position, bool flipped);
double loom_menu_width(double screen, double minimum);

typedef struct { double fraction, scale, opacity, radius; } LoomBubbleFrame;
typedef struct { double fraction; LoomControlRect rect; double opacity, fadeStart, fadeEnd; } LoomMenuRevealFrame;
double loom_bubble_duration(void);
size_t loom_bubble_frames(double scale, double radius, double width, double height, LoomBubbleFrame *_Nonnull frames, size_t room);
size_t loom_menu_reveal(double x, double y, LoomControlRect shape, double seconds, const double *_Nonnull samples, size_t length, double band, LoomMenuRevealFrame *_Nonnull frames, size_t room);
typedef struct { intptr_t hovered, highlighted; bool stop; } LoomHitRow;
LoomHitRow loom_menu_rows(uint64_t page, const uint8_t *_Nonnull rows, size_t count, double x, double y, bool highlight);
intptr_t loom_menu_match(const uint8_t *_Nonnull rows, size_t count, uint8_t kind, intptr_t selected, bool repeated, bool plain);
LoomBubbleFrame loom_menu_pose(double opened, double closed, double time, bool still, double radius, double width, double height);
typedef struct { double rim, hairline, ground; bool glass, hosts, raster, veiled; } LoomPanelLook;
LoomPanelLook loom_panel_look(bool wantsGlass, bool veil, bool glass, bool dark, bool hosts, bool raster);
typedef struct { bool same, visible, main; } LoomMenuWindow;
uint8_t loom_menu_main(bool took, bool active, bool same, bool visible, LoomMenuWindow previous, LoomMenuWindow key);
size_t loom_menu_title(size_t length, bool remove);
bool loom_menu_return(bool down, uint16_t key);
uint8_t loom_menu_command(uint32_t first, size_t length, uint16_t key, bool command);
bool loom_menu_purify(const uint8_t *_Nonnull rows, size_t count, uint8_t *_Nonnull kept);
double loom_menu_delay(uint8_t kind);
typedef struct { double value, middle; bool valid; } LoomMenuSliderBounds;
LoomMenuSliderBounds loom_menu_slider(double low, double high, double value, bool hasMid, double mid);
double loom_menu_tile_size(double size);
bool loom_menu_element_opens(bool hasMenu, bool disabled);
intptr_t loom_menu_segment(double x, const LoomControlRect *_Nonnull frames, size_t count);
LoomControlRect loom_menu_point(LoomControlRect frame, bool hasLocal, double lx, double ly);
bool loom_menu_reveal_valid(const double *_Nonnull values, size_t count, double band);
typedef struct { size_t start, end; } LoomMenuSpan;
LoomMenuSpan loom_menu_typed(const uint8_t *_Nonnull text, size_t count);
typedef struct { uint64_t id, source; uint32_t title, searchable, equivalent; uint8_t flags; } LoomMenuRowText;
typedef struct { LoomBridgeAnswer stack; uint64_t keyboard, revision, load; intptr_t selected, hovered, timer, dismiss, childParent, present, openAfter, row; uint8_t action; bool selects, reveals, hovers, cleared, stops, rest, cancels, opens, quiet; } LoomMenuStep;
typedef struct { uint64_t page; double x, y, screenX, screenY; LoomControlRect submenu; bool handles, rested, pending; } LoomMenuPointerEvent;
typedef struct { double time; uint32_t name, characters, prefix; bool rtl, withCommand, repeated, shortcut, enter; } LoomMenuStroke;
typedef struct { uint64_t request; intptr_t under; bool nonempty, sameSource, hasSource; } LoomMenuArrival;
LoomMenuStep loom_menu_stack_rows(uint64_t stack, size_t level, intptr_t parent, bool submenus, bool from, double x, double y, bool pending, const LoomMenuRowText *_Nonnull rows, size_t count, const uint8_t *_Nonnull text, size_t size);
LoomMenuStep loom_menu_stack_select(uint64_t stack, size_t level, intptr_t row, bool reveals);
LoomMenuStep loom_menu_stack_arm(uint64_t stack, size_t level, intptr_t row, bool handles);
LoomMenuStep loom_menu_stack_pointer(uint64_t stack, size_t level, LoomMenuPointerEvent event);
LoomMenuStep loom_menu_stack_exited(uint64_t stack, size_t level, bool handles);
LoomMenuStep loom_menu_stack_cancel(uint64_t stack, size_t child, uint64_t keyboard, bool inside, intptr_t under);
LoomMenuStep loom_menu_stack_key(uint64_t stack, LoomMenuStroke stroke, const uint8_t *_Nonnull text, size_t size);
LoomMenuStep loom_menu_stack_child(uint64_t stack, size_t level, intptr_t row, bool empty, bool canLoad);
LoomMenuStep loom_menu_stack_focus(uint64_t stack, intptr_t row, bool keyboard);
LoomMenuStep loom_menu_stack_loaded(uint64_t stack, size_t level, intptr_t row, LoomMenuArrival arrival);
#endif
