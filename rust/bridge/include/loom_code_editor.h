#ifndef LOOM_CODE_EDITOR_H
#define LOOM_CODE_EDITOR_H

#include "loom_bridge.h"

typedef struct { double x, y, width, height; } LoomCodeFrame;

typedef struct { int64_t width, height, columns, cellWidth, cellHeight; } LoomCodeSheet;
typedef struct { int64_t width, height; LoomCodeFrame label, picture, topDownLabel, topDownPicture; } LoomCodeCell;

LoomCodeSheet loom_code_sheet(LoomCodeCell *_Nonnull initializedCells, size_t count);

LoomBridgeAnswer loom_code_literal(uint64_t limit, const uint8_t *_Nonnull input, size_t length);
LoomBridgeAnswer loom_code_chrome(bool dark);

#endif
