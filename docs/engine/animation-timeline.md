# Layer animation timeline

The portable host uses the [Rust animation clock](../../rust/animation-clock/src/timeline.rs) for slides, changes of size, fades and window keyframes. A view starts a slide or fade through `LoomHostView`. The frame clock calls `LoomHostMotion.advance(to:)` once for the whole batch.

Rust owns the model, presentation, slot generations and tracks. It constrains opacity, samples keyframes and resolves interruptions. A window can use the clock handle and the track IDs to sample the same curves during drawing. When a transition reverses, the host also sees the continued position used by the window.

The [clock call](../../rust/bridge/src/clock.rs) takes an initialized array of 64-bit words that the host keeps between calls. The first three words hold the number of running tracks, the ID from an allocation and the number of completions. Each allocated slot has three words for x, y and opacity. Allocation writes all three, including on reuse. A tick overwrites only changed values. Completion tokens and outcomes follow the slots in delivery order.

The same clock plays the [animations of layers](../../rust/bridge/src/clock/layers.rs). `LoomLayerRuns` sends each animation once, as a key path, values and a timing. Rust keeps the runs of a layer and [adds them up](../../rust/motion/src/layer_motion/runs.rs). After the slots, the answer to a tick has one block for each layer that changed: its runs, the shown value of each property, the tracks a window can draw and the next moment that needs a frame. A value also names its parts that still follow the layer, so a changed `position` or `opacity` needs no call. Dragging, hit tests and pictures read `shownFrame` and `shownOpacity` from the last block. The answer also carries the next moment at which any layer changes, and the host makes no tick before it. Swift keeps only what Rust can't hold: the completion closures and the pictures and paths that a run switches between.

Keyframes that a window can't draw as tracks, such as repeated, reversed, delayed or eased ones, are sent once in the same way. Their block holds the whole pose: offset, scale, opacity, corner radius and mask.

The host keeps native completion closures until Rust finishes or cancels a motion. Each token identifies one generation of a slot. A completion can replace another motion, even in the same slot. Changes submitted during delivery wait for the other completions from that batch.

The [timeline tests](../../rust/animation-clock/tests/timeline_frames.rs) exercise shared sample times, interrupted tracks and slot reuse. [Host tests](../../Tests/LoomUIPortableTests/PortableAnimationEndsTests.swift) cover callback delivery and view lifetime.
