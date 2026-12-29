#ifndef LOOM_WIRE_BYTES_H
#define LOOM_WIRE_BYTES_H

#include "loom_bridge.h"

uint32_t loom_wire_sha256_digest(const uint8_t *_Nonnull bytes, size_t count, uint8_t *_Nonnull output, size_t length);
uint32_t loom_wire_sha256_hmac(const uint8_t *_Nonnull key, size_t key_length, const uint8_t *_Nonnull bytes, size_t count, uint8_t *_Nonnull output, size_t length);

#define LOOM_WIRE_BYTES_ROOM 312

#define LOOM_WIRE_BYTES_DEFLATE 0u
#define LOOM_WIRE_BYTES_ZLIB 1u
#define LOOM_WIRE_BYTES_ZSTANDARD 2u
#define LOOM_WIRE_BYTES_BASE64 3u

#define LOOM_WIRE_BYTES_CRC32 0u
#define LOOM_WIRE_BYTES_ADLER32 1u
#define LOOM_WIRE_BYTES_XXHASH64 2u

#define LOOM_WIRE_BYTES_JSON_NULL 0u
#define LOOM_WIRE_BYTES_JSON_FALSE 1u
#define LOOM_WIRE_BYTES_JSON_TRUE 2u
#define LOOM_WIRE_BYTES_JSON_INT 3u
#define LOOM_WIRE_BYTES_JSON_LONG_INT 4u
#define LOOM_WIRE_BYTES_JSON_DOUBLE 5u
#define LOOM_WIRE_BYTES_JSON_STRING 6u
#define LOOM_WIRE_BYTES_JSON_LIST 7u
#define LOOM_WIRE_BYTES_JSON_RECORD 8u

LoomBridgeAnswer loom_wire_bytes_unpack(uint32_t kind, const uint8_t *_Nonnull input, size_t count, size_t expected);
uint32_t loom_wire_bytes_unpack_into(uint32_t kind, const uint8_t *_Nonnull input, size_t count, uint8_t *_Nonnull output, size_t length);
uint32_t loom_wire_bytes_checksum(uint32_t kind, const uint8_t *_Nonnull bytes, size_t count, size_t start, size_t end, uint64_t *_Nonnull sum);
size_t loom_wire_bytes_json(uint8_t *_Nonnull bytes, size_t count, size_t nodes, size_t depth, bool is_strict, uint64_t *_Nonnull words, size_t length);

#endif
