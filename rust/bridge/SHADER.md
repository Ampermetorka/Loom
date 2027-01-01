# Shader programs

LoomCore passes shader blocks to `loom_shader_source` in a `LoomRustPacket` (`LPI1` framing) containing `[file, blocks]`.

Each block is either:

- `[line, source]` for trusted Metal source, or
- `[line, name, kind, program]` for a portable shader program record (`v`, `kind`, `g`, `gv`, `f`).

For a portable block, Rust checks `Program::valid_name(name)`, validates `program` with `loom_shader_program::Program::from_value` (including rejecting nonfinite literals and checking limits), verifies that `program.kind.name() == kind`, and lowers it with `Program::metal_source(name)`. Invalid portable blocks are omitted.

The Metal answer is UTF-8 bytes, capped at 16 MiB. The portable language lexer limits source to 256 KiB.
