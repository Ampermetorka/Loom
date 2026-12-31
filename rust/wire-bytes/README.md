# loom-wire-bytes

Reading of bytes for the other crates: inflate and zlib, Zstandard, Base64, JSON, SHA-256, CRC-32, Adler-32 and xxHash64. It also writes packed PNG pictures. No `unsafe`, no other packages.

## How much one unpacking may grow

`inflate_raw`, `inflate_zlib` and `decode_zstandard` take the exact length of the result as `expected`. They give back exactly that many bytes, or `None`. The crate sets only the bound that the format itself has:

- **inflate and zlib:** at most 1,032 bytes for each byte of input
- **Zstandard:** at most 32,768 bytes for each byte of input, the memory grows with the output

So `expected` is the limit, and **the caller has to give a real one**. A small file can name any length it likes. Never pass on a length from a file before it is compared with a limit of your own:

1. Calculate the length from sizes that are checked already, for example width × height × 4.
2. Compare it with the most this kind of file may need, and refuse the file if it is larger.
3. If a file has many packed parts, count them together, not each one alone.

What the callers allow today:

| Caller | Most for one call | Together |
| --- | --- | --- |
| Pictures of Aseprite files | 16 MB | 16 MB for the file |
| Files of asset archives (ZIP) | 16 MB | 16 MB for the archive |
| Layers of Tiled maps | 4 MB, one map has at most 1,048,576 cells | the layers share the same number of cells |
| KTX2 textures in glTF models | one byte for each pixel, at most `source_pixels` | one after another |
| PNG textures in glTF models | up to 8 bytes for each pixel, at most `source_pixels` | one after another |

A new caller adds its line here.

## When the length isn't known

`inflate_raw_bounded` and `inflate_raw_bounded_into` take `InflateBounds` in place of the exact length: the most bytes and blocks, the window, and whether the bytes before damage are kept. They say how much of the input was read, so the caller can check what follows the stream. The memory grows with the output and never past `limit`. `expected` is only a first guess, and it is cut to the bound of the format too.

## From Swift

`LoomBase64` in `Sources/LoomWireBytes` calls this crate through `rust/bridge`: Swift gives the buffer and Rust writes into it. Tests in Swift unpack compressed fixtures through the same function, `loom_wire_bytes_unpack_into`. For deflate, zlib and Zstandard the buffer is `ROOM` bytes longer than the result, because short copies are always done with full width.

## A whole JSON document in one call

`LoomJSON.parse` and `LoomJSON.decodeUTF8` in `Sources/LoomCore` call `document::read` of `rust/asset-values` once for a document. It reads the text with the scanner of this crate and answers with one packet. Swift makes the values from the packet and never looks at the text again:

- **First comes the value,** with its length in front. A record is the number of its shape and its values in the order of the keys. Rust moves the values into this order.
- **Then come the shapes,** the sorted keys of the records. Swift reads them before the value and looks up each shape once.
- **Equal keys are Rust's work too:** `é` and `e` with an accent are one key. The first value stays, or the whole document is refused if the caller asks for unique keys.
- **Records with the same keys in the same order share one shape.** Rust remembers at most 1,024 orders of at most 64 keys, and at most 16 keys may follow the same keys. A record outside these limits brings its own shape.

Swift gives the limits: the most values and the greatest depth. `decodeUTF8` allows at most 2,000,000 values and a depth of 48, `parse` 8,192 values, a depth of 24 and 65,536 bytes.

## Compared with Swift

`python3 -B rust/wire-bytes/compare.py <folder>` gives Swift and Rust the same input, ordinary, damaged and random, and shows every difference. The unpackers of Swift are this crate now, so a tree without them is compared with the files of ec8a79513, the last commit with the old Swift unpackers. With `--swift-tree <folder>` it takes the Swift files of another checkout. Their answers are recorded in `tests/recorded.txt` too.
