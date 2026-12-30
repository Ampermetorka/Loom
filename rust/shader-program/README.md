# Loom shader programs

This crate handles the portable shader IR. LoomCore uses it through the [shader bridge](../bridge/SHADER.md). Its only dependency is the workspace strings crate for canonical key comparisons. Swift keeps the language front end, document values, texture lookup and renderer scheduling.

`Program::from_value` reads the version 1 record at `meta.shaders[name].program`. `Program::value` produces that record in sorted key order. A compiler embedding it must intern the strings and shapes together with the rest of the document. There is no separate shader file format.

`Program::encode` and `Program::decode` isolate one such value for comparison. They use the document string table, shape table and shaped value bytes with initially empty tables. They omit the document magic, document version and other document fields. The reader uses the default document limits. Use `decode_bundled` for the bundled value depth. Directly constructed programs must pass the same structural and semantic checks before use.

Run from this directory.

```sh
cargo test --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## Evaluating a program

`Machine::<8>::new(&program)` checks the IR, charges the same logical register and call-depth limits as Swift, then resolves operands and reuses dead temporary storage. Each live component occupies one array of lanes. Make one machine per worker and reuse it. `set` and `set_argument` update uniforms. The first run after a change evaluates the uniform part of the program. `set_lanes` supplies per-point inputs. `run_with` returns channel-major values for the active bits in its mask. `row` fills a slice of RGBA pixels and masks the last block. A sampler receives the image, UV and optional LOD. `run` uses a zero sampler.

The caller still applies the page work budget using `Program::work` and `Machine::cost`. The fragment evaluator handles one block at a time. The host owns texture decoding, color conversion, caching and parallel scheduling. `Quad::unpack` reads one complete 20-float instance. `Coverage` preflights a group of placements and restores the placer. `Placement::draw` blends into a dense slice or a sparse `PlacedLayer`.

`Program::metal_source(name)` and `Program::wgsl_source()` emit complete strings. Metal names use the identifier check from `LoomShaderCode`. Expressions that duplicate operands can grow exponentially. Both emitters stop at 16 MiB per module with `shader source is too large`.

## Answers of the last Swift

`tests/recorded.bin` holds programs with the answers of the last Swift implementation, 4def79d1f1058af0f3d139b44c582764a3a59552. `tests/recorded.rs` reads, writes and runs all of them again. It compares the canonical bytes, the work estimate, both GPU sources, the machine cost, the sampler calls, the bits of every active output component and the full error text, including offsets. It repeats the four Swift points in reverse order in the high Rust lanes. Placed sprites are compared with the visit order, the tile allocations and the coverage decisions. Three of the built-in gradients are drawn at 128 by 96 pixels and compared by the sum of all output bits.

Programs with nonfinite literals exist only in memory. The recording keeps such literals as finite placeholders and the test restores them. The document decoder always performs the finite check. Only the typed compiler path accepts nonfinite literals. NaN payloads are ignored when comparing two NaNs.

Programs with sines, exponents, logarithms or powers, the placed sprites and the three pictures depend on the C library of the system. Their answers are compared on Linux x86-64 only.
