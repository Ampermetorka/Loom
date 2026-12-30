#ifndef LOOM_WALLPAPER_H
#define LOOM_WALLPAPER_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { float red, green, blue; } LoomWallpaperRGB;
LoomVectorPoint loom_wallpaper_canvas(double width, double height);
LoomControlRect loom_wallpaper_ends(double width, double height, double rotation);
void loom_wallpaper_phase(int64_t phase, LoomVectorPoint *_Nonnull points, size_t count);
size_t loom_wallpaper_tiles(LoomControlRect frame, double w, double h, bool tiled, bool bottom, LoomControlRect *_Nonnull tiles, size_t count);
void loom_wallpaper_pixels(size_t width, size_t height, size_t stride, bool padded, bool flip, const LoomWallpaperRGB *_Nonnull colors,
                           const LoomVectorPoint *_Nonnull points, size_t length, uint8_t *_Nonnull bytes, size_t count);
#endif
