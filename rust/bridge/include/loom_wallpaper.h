#ifndef LOOM_WALLPAPER_H
#define LOOM_WALLPAPER_H
#include "loom_bridge.h"

typedef struct { float red, green, blue; } LoomWallpaperRGB;
void loom_wallpaper_pixels(size_t width, size_t height, size_t stride, bool flip, const LoomWallpaperRGB *_Nonnull colors,
                           size_t length, uint8_t *_Nonnull bytes, size_t count);
#endif
