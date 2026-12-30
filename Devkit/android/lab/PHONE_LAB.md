# Loom phone lab

## One alternating request (requires pair-v1 on the relay and broker)

From `Devkit/android/lab` with this driver on **both** revisions, first build your baseline. Keep the same settings on both sides.

```sh
./build.sh && cp "$LANE_DIR/phone-lab/lab.apk" "$LANE_DIR/old.apk"
```

Make the change. Then run

```sh
LAB_SLOT=b ./build.sh
name="$FW_LANE-$(date -u +%H%M%S)-pair"
bash send-pair.sh "$name" rust "$LANE_DIR/old.apk" "$LANE_DIR/phone-lab/lab.apk" list chat
```

For the full host use `./build.sh app` for both builds, `app` in place of `rust` and explicit scenes like `app-list`. Use `swift` for two LAB_SWIFT builds. Read the returned file with `python3 -B read.py "$HOME/farm/night/results/$name.json"`. The broker installs each version once and alternates A B A B. Each launch samples once after the scene is ready (200 ms standalone, 220 ms after rows in app). Durations and gesture paths are unchanged.

For a quick decision both pairs must agree on every scene. A gain or loss must reach 8% in main-thread CPU per presentation or presentations/s with neither metric nor missed fraction moving against it by over 3% (3 points for misses). Within 3% on all three is similar. Otherwise a third pair runs, and disagreement stays inconclusive. Idle uses all three pairs. Always check raw trials, heat and clocks before accepting a result. A change of refresh rate, viewport or backend stops the run. Its raw samples are under `diagnostics` on updated brokers and cannot be compared. Ordinary send.sh keeps its original warm-up and three repeats.

## Full TelegramHost on the Studio

Start in a clean Telegram farm slot with Loom on `rust` including the app lab. If the checkout lacks `packages/TelegramHost/Android/lab.py`, load the Telegram bundle once. This leaves the Loom checkout in place.

```sh
git fetch --no-tags --no-recurse-submodules https://github.com/TelegramMessenger/Telegram-macOS.git loom
git fetch --no-recurse-submodules ~/farm/handover/phone-lab/telegram.bundle refs/tmp/phone-lab-app
git switch --detach --no-recurse-submodules FETCH_HEAD
cd packages/Loom/Devkit/android/lab
time ./build.sh app
name="$FW_LANE-app-$(date -u +%H%M%S)"
bash send.sh "$name" app-rest app-list
python3 -B read.py "$HOME/farm/night/results/$name.json"
```

Edit in your slot and repeat from the build line. The builder includes uncommitted edits and holds `~/farm/shared/phone-lab/build.lock` until it has copied the signed APK into your lane. Leave this cache in place. A warm Rust edit took 32 s. Swift implementation edits took 107 s in TelegramHelpers and 146 s in ChatListUI. The builder replays SwiftPM's compile and link commands for a single target. A changed module interface, new files or a different source base can require a full build.

The app starts a fresh offline sample with no permissions. Use only the relay. The seven ordinary app scenes run three times each. Send `app-rest` (15 s) and `app-list` together. Use a new name for `app-chat`, `app-menu`, `app-modal`, `app-settings` or `app-tabs`. The driver resolves elements and sends touches and Back through the Android host. The three list flings run last so they can leave the top chat offscreen. Compare `initial_rows` and `rows` if there is no scrollbar offset. Check `variant` is `app` and each run has a null `error`.

Read `fps`, `per_100_frames` or `per_second` at rest. `missed` estimates unfilled refresh slots through the last presentation, limited to frame overruns at rest. `cpu_ms` gives thread time per frame. `cpu_totals_ms` splits the whole run. `waiting` counts CPU during surface acquisition, `submit_work` the rest of submission. `swift_frame` excludes nested stages, `swift_inclusive` includes them and `when_swift_ran` omits frames without a Swift call. `ms` is wall time. `ms.off_cpu` counts time off the processor. Codes 1–9 count presentations, Swift frames, stagings, placements, refills, queued stages, advances, misses and glides. Codes 10–19 match `RWPLTSCIXN` in `reasons` (redraw, wake, pace, link, turn, scroll, cursor, picture, text, window). Higher codes identify request sites.

## Full app flings

Use the Telegram bundle and app build above. Keep at most one request in the queue per lane. Pair-v1 runs one long scene in both slots, once per launch. Choose history-fling or list-fling.

```sh
name="$FW_LANE-$(date -u +%H%M%S)-fling"
bash send-pair.sh "$name" app "$LANE_DIR/old.apk" "$LANE_DIR/phone-lab/lab.apk" history-fling
python3 -B read.py "$HOME/farm/night/results/$name.json"
```

On the Studio, from the same directory, use a disposable portable TelegramHost in your slot. The first build includes Swift and the four Mac decoder services. It enables OnDeviceSpeech’s existing Loom dependency in the disposable copy. For the next comparison relink the window library at each Loom revision, leaving Telegram unchanged. Use revisions with the same Swift bridge as the build. For a change outside that bridge, `relink COMMIT DELTA_BASE` takes GPUI and media at COMMIT and applies only the Rust diff DELTA_BASE..COMMIT to the original Rust tree. Use the same DELTA_BASE for both runs and record the host revision. A conflicting diff stops the build.

```sh
bash app-headless.sh build
bash app-headless.sh relink COMMIT
time bash app-headless.sh history-fling
time bash app-headless.sh list-fling
```

Each command prints a private directory containing trace.log and result.json. Headless uses a 400 × 800 window at 2× and a 90 Hz test clock. Use its counts and causes for diagnosis. Only the Android release run measures phone speed, GPU work and presentation. Headless counts paints.

The stress recipe seeds 1,200 messages per history. The driver resolves a seeded chat row by ID, taps it and waits for visible history. The list sample adds 500 chats. Ten touch flings travel five times toward older rows, then five back, with 975 ms after each release. Check the eleven visible ID sets in `checkpoints`. The m keys are local row numbers allocated by ChatHistoryListBindings, not Telegram message IDs. The reader requires keys beyond the initial 50-row allocation and a return to the opening batch, motion in both directions and a first cause for each Swift call. For direct evidence of the load, run `LAB_TRACE=1 bash app-headless.sh history-fling` and check `core.update` in history.log. Leave tracing off when timing.

Read `ms.main` and `cpu_ms.main` at p50, p90 and p99. Compare `per_100_frames.swift_draws` to the share of draws that entered Swift. `swift_draw_first` counts the first cause once per such draw. `per_100_frames.swift_frames` and `swift_first` include repeated callbacks. The cause is the first pending request site or the first frame reason (0 if unknown). In `gaps` the ten largest presentation intervals include total wall, CPU and off-CPU time, frame stages [wall, CPU], remaining time outside that frame, Swift causes and source counts. `other_work` gives [calls, wall, CPU, longest wall] for loop operations such as input and runnable tasks. These operations may contain a frame. Do not sum them into stage totals.

## Launch of the offline app

Build the full host as above. Send this scene alone. The ordinary relay handles the complete cycle in one request.

```sh
name="$FW_LANE-$(date -u +%H%M%S)-start"
bash send.sh "$name" app-start
python3 -B startup.py --timeline "$HOME/farm/night/results/$name.json"
```

The initial process seeds the sample account, including a deliberate 1.5 s wait. It is reported separately as `setup`. A non-exported activity in a separate process then starts the app twice with that account (`cold` and a repeat with hot caches, `warm`). Both start new processes. Android's file cache is left alone. The helper waits for Android to report the old process’s exit through a private Binder before starting the next one. It then covers the app until it stops, then closes to return to that same process (`resume`). Partial checkpoints have done=false and are excluded. The reader rejects a wrong PID sequence, a missing stop, an empty list or a failed scroll.

Times are milliseconds from Android's process start or the start of Activity.onResume. First means the host submitted a presentation. Rows means a presented layout with three visible chat rows. The driver immediately flings through Android touch input. Smooth is the end of the first four consecutive presentation intervals within 1.25 refresh periods each in the first second of the fling. A dash means no such sequence. These are host times, before the display scans out.

The timeline shows elapsed, thread and process CPU deltas between markers on the same thread. When Android permits it, read_bytes is storage traffic and rchar includes cached reads. GPU and page spans are summed per operation and can overlap. Each frame records presentation time, wall and thread CPU in `startup.frames`. Slow loop operations include nested frames, so never add their totals. RSS and peak RSS are in MiB. Preserve the complete JSON for each run.

## Standalone lab

In the same farm slot, use Loom's `rust` checkout after `~/farm/night/sdk.ready` appears. From Telegram run

```sh
cd packages/Loom/Devkit/android/lab
time bash build.sh
name="$FW_LANE-$(date -u +%H%M%S)-a1-old"
bash send.sh "$name" list chat push back modal menu tabs glass idle
```

Select any subset. Extra scenes include `swipe` and `folders`. The first build fills `$LANE_DIR/phone-lab`. Rebuild after editing. Use `LAB_VARIANT=label bash build.sh` to label a build. For pairs, keep one prefix with `a1-old`, `a2-new`, `a3-old`, `a4-new`. The script copies the APK to `$FW_HANDOVER/phone` and renames the request last. Use only the relay. The queue can take longer than the run.

For an optional Swift comparison after `~/farm/night/swift.ready` appears, continue in the same shell. The first Swift build fills another cache.

```sh
time LAB_SWIFT=1 bash build.sh
bash send.sh "${name%-a1-old}-a2-new" list chat push back modal menu tabs glass idle
```

Read all results for that prefix together once the relay finishes.

```sh
dir="$HOME/farm/night/results"
python3 -B read.py "$dir/${name%-a1-old}"*.json
cat "$dir/${name%-a1-old}"*.txt
```

Verify `variant`, `done` and the three runs per scene. Discard runs with errors. Main times are p50/p90/p99 in ms. Other columns show medians. A dash means unavailable. JSON has all percentiles, thermal headroom and age, CPU kHz and GPU sample count. Presented means handed to Android. Misses estimate unused display intervals during motion. Idle observes five seconds. Main includes surface waits and can overlap GPU time, which spans the timed passes. Pages and synthetic pictures are warm.

Compare wall time (`ms`) with frame-thread `cpu_ms` for blocking. `vsync_age` estimates elapsed time since refresh using recent Choreographer callbacks. The reader shows mid-run MHz. `cpu_khz` samples at the end. Exclusive stages cover surface acquisition, uploads, encoding, finishing the command buffer, queue submission, presentation and polling. Per frame, `submit` sums acquire, finish, queue and present. `prepare` includes staging, encode and poll. `render` covers the renderer. `main_less_acquire` removes the acquire interval.

Counts are per run. Placements count page callbacks, swiftCalls counts Swift frame and scroll callbacks, allocations count the Rust allocator. Points include the 24 pt drag. Compare list and glass at the same Hz and `scroll_mode`. When retention is unavailable, `swift-per-frame` applies the Android fling curve through Swift on every frame. Swift drives the base list or chat only in the optional build. Its time includes bridge work and excludes timed page steps and placement. Rust drives overlays and motion in both.

To add a scene, put a file in `pages/`, add its name to `SCENES` in `lab.rs`, select `document!("name")` in `draw` and set motion and duration in `draw` and `begin`. Run `bash headless.sh` for day and night checks, then build and send.

Each run samples `memory` after the frame timers and allocation counter stop. `vm_rss_kib` comes from `/proc/self/status`. `graphics_kib` is Android Debug.MemoryInfo's `summary.graphics`. A device may report zero even with live GPU resources. `total_pss_kib` includes Android's graphics attribution. Never add graphics to RSS or PSS. `mapped_rss_kib` groups resident pages by mapping name when the kernel exposes smaps. Native heap size, allocated and free bytes come from Android Debug. Rust live bytes count allocations made through the lab allocator.

`renderer_bytes` describes the last drawn frame. Atlas page totals separate images from glyphs and vectors. The peak excludes spares. Staging counts pooled buffers, with CPU atlas scratch separate. Frame size is for one RGBA surface image, excluding platform padding and extra swapchain images. Depth and effect images use the base-level dimensions and format, assuming four bytes per sample for opaque formats. Expired effect images are the subset with no live owner. Group size counts targets used in the frame. Device allocation and reserve depend on driver support. These numbers overlap the process totals. Missing or null fields mean unavailable.

Both the standalone and full app lab report the `picture_bytes` breakdown in each scene's `memory`. The categories count unique CPU buffers by image identity, first by source and then by additional reduced, prepared, blurred and retired images. A shared image is charged once. These are renderer-owned pixels, excluding Swift caches, decoder scratch and GPU copies. Native heap and mapping totals include some of those same pixels. Mapping names give estimates. `summary.code` from Android and file-backed RSS have different definitions.

Before a transition, `atlas_reserved` and `effect_reserved_layers` count the unclaimed picture page and layers prepared while idle. The spare atlas pool and live effect images exclude these reservations. `effect_uploads_cpu` and `effect_uploads_gpu` include the reusable uniform buffers and the spare prepared for the first transition.

The memory sample also reports total, native and Java private dirty memory and native and Java PSS from Android Debug.MemoryInfo. When smaps is readable, `mapped_pss_kib` and `mapped_private_dirty_kib` follow the same grouping as `mapped_rss_kib`. Mapping totals and Android estimates have different scopes. Native includes Swift, Rust and other libraries.

The app lab adds `page_storage` after timing ends. It counts live page handles, readable snapshots, layout nodes and unique documents. It also measures the item array and distinct packed rows of the frame on display. The byte counts are lower bounds for instance and property arrays, layout nodes and access data, display commands and compiled document tables. They omit spare capacity, nested allocations, constants, images and application caches. Busy pages are skipped. These allocations are already part of the process heap.
