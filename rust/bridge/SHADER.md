# Shader programs

LoomCore gives a document program or the typed output of LoomCompiler to loom_shader_program. Mode 0 reads a document and rejects nonfinite literals. Mode 1 checks typed input. Mode 2 can print a bare return or a single-scalar matrix constructor in an unfinished typed function. Document validation, work estimation and CPU compilation reject both. Typed in-memory programs can contain nonfinite literals. An error message is a bytes answer. Success keeps a checked Program. Swift owns the handle in LoomBridgeObject and shares it between copies until a field changes.

The bridge compares exact words and the reading mode for up to eight recent records of at most 4,096 words each. The index uses weak references. A program or any of its workers keeps the checked code alive. Larger programs reuse their own handle without a second copy of the input.

A program builds its CPU instructions once, on the first request for a worker. Workers share immutable instructions and have separate registers. A worker of a material has four lanes, one for each point of a run. All other workers have eight. A busy worker or layer refuses re-entry. A Swift machine that samples textures owns a numeric slot until it is released. The first 64 live samplers have individual slots in a fixed table. Further samplers use a dictionary. The synchronous callback returns a color by value. No registry lock is held across execution, visits or sampling.

## Program data

Swift extracts version 1 and the kind from the Loom record. It resolves text numbers with Swift's numeric conversions. Remaining fields occupy at most 2,097,152 native u64 words. The first word is the kind index in LoomShaderKind.allCases, followed by g, gv and f. The value tags are

| Word | Value |
| --- | --- |
| 0 through 0xffffffff | unsigned immediate integer |
| 0x100000000 + n | list of n values, with n at most 1,048,576 |
| 0x200000000 | signed integer bits in the next word |
| 0x200000001 | binary64 bits in the next word |
| 0x200000002 or 0x200000003 | false or true |
| 0x200000004 | null or unsupported value |
| 0x200000005 | function followed by p, l, r and b |

Swift asks for fields only to expose the public syntax tree. The reply is a stream of little-endian u32 words in canonical record order. The top level is f, g, gv and v. Functions are b, l, p and r. Lists start with their length, scalars use one word, floats use their binary32 bits and the kind string is already known. The Metal and WGSL answers are UTF-8 bytes, capped at 16 MiB each. The portable language lexer limits source to 256 KiB.

## Drawing

Lengths count elements. Machine info is three u64 words holding binary64 cost bits, the input mask and the register byte count. The slot buffer has 117 groups of four floats. Groups 0 through 7 hold arguments. Each input has four groups in LoomShaderInput order, one per component with four lanes. The last input is a 3 by 3 matrix and uses five more groups. A bit for each argument followed by each input marks changes. A run takes a four-bit active mask and writes four groups in channel order. Mode 16 returns the placement matrix.

A frame writes width times height interleaved RGBA float pixels at pixel centers in one call. The texture callback gets an image index, UV, an optional level and a four-float result. A record draw takes time followed by up to eight RGBA arguments, then a separate array of 20-float instances in LoomShaderInstanceSpec order. Blending uses an initialized destination. The border checks its length, alignment and overlap with both inputs before borrowing it.

A side is at most 16,384 pixels. Dense destinations and actual sparse tile storage are limited to 16,777,216 pixels. Sparse preflight accounts for edge tiles and tiles already owned. The scheduler retains the 512-instance, one-eighth-area test. Drawing allows overlapping sprites to cover up to 512 times the destination area. Coverage::add checks this and the remaining work before Placement::draw. A refused draw cannot populate the picture cache.

Swift visits nonempty pixels in first-touch tile order, row by row. Each call to loom_shader_tiles copies the next tile into the same Swift array of 1,024 RGBA values and returns its starting pixel index, row width and pixel count. A zero count ends the visit.

Packed records count scanned boxes separately from shading. Like InstanceRaster.pixels, each record charges the smaller of the clipped box and w × h + w + h + 1, where w and h are the scaled side lengths before rotation. Draws reject nonfinite costs. The upper bound remains 600 million work units, including both passes over sprite placements.
