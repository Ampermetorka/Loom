# Tool comparisons

The CLI comparisons for `test`, `tree`, `run`, and `budget` need a macOS Swift reference executable built before those commands moved to Rust. Use the Swift `loomc` from `2dac42f87` as the reference and the current Rust executable as the candidate. This also applies to the format, layout, mock, scroll, and query comparisons that use those reference commands.

## Editor window and preview comparisons

The two drivers run the current seeded commands through the Rust examples and check each reply against independent Swift. From the repository root, give each comparison its own output directory.

```sh
out=$(mktemp -d)
python3 -B rust/tools/proof/editor_window.py "$out/editor"
python3 -B rust/tools/proof/preview.py "$out/preview"
```

The defaults use seed 4622 and 3,000 cases. They need Python 3 with `lzma` and Cargo. A checkout without Swift or Git history works. Add `--built` to reuse the Release example. Each directory keeps `commands.txt`, `swift.txt` and `rust.txt` for inspecting differences. Preview also keeps the two output files, `swift-sheet.png` and `sheet.png`.

## Repeat a seed against Swift

A different seed or case count builds the original Swift driver. The Git objects for [9f55be6c020e6c62442d9d5108457d481fd8d9e2](https://github.com/TelegramMessenger/Loom/tree/9f55be6c020e6c62442d9d5108457d481fd8d9e2) must already be local. The scripts read just the required sources and stubs into a temporary directory, with Git fetching disabled. Set `SWIFTC` to choose a compiler. For another live run, `--built` requires the Swift program saved by a previous build from this revision and checks its digest.

```sh
python3 -B rust/tools/proof/editor_window.py "$out/editor" --seed 6692 --cases 3000
python3 -B rust/tools/proof/preview.py "$out/preview" --seed 6692 --cases 3000
python3 -B rust/tools/proof/preview.py "$out/preview" --seed 6692 --cases 3000 --built
```

For the default input, `--record` forces a fresh Swift build and comparison. A successful run saves the Swift stream in `recording.xz` under the output directory. It leaves the checked-in files alone.

```sh
python3 -B rust/tools/proof/editor_window.py "$out/editor" --record
python3 -B rust/tools/proof/preview.py "$out/preview" --record
```

We used Python 3.12 for both recordings.

- Editor window used Apple Swift 6.4.4 on macOS arm64.
- To reproduce preview, use Swift 6.2.3 on Linux x86_64, as in [#6488](https://github.com/TelegramMessenger/Loom/pull/6488). The `SY` key `symbol:star:0X8.8:gray` has size 8.5 there. Swift 6.4.3 on Linux and Apple Swift 6.4.4 return `nil` for that spelling. Live comparisons on those runtimes report the difference and fail. At 3,000 cases this accounts for 43 replies with seed 4622 and 44 with seed 6692. The lowercase prefix `0x` works on all three.

Both macOS and Linux ran all 23,314 preview commands for each seed. We kept the first 20,314 replies from Apple Swift after checking their SHA-256 against the same prefix from Linux Swift 6.2.3. All 3,000 `SY` replies came directly from Linux Swift 6.2.3. We then verified the SHA-256 of the entire stream against that Linux run, using the same output path marker on both sides. Only seed 4622 is stored here.

## What the recordings check

The generators retain the sequences from [0cc0ac9ff](https://github.com/TelegramMessenger/Loom/tree/0cc0ac9ff38437787419c7d8a23b06e46c7a8b2d/rust/tools/proof). Only the Swift code comes from the earlier revision. Its [editor driver](https://github.com/TelegramMessenger/Loom/blob/9f55be6c020e6c62442d9d5108457d481fd8d9e2/rust/tools/proof/editor_window/driver.swift#L236-L250) and [preview driver](https://github.com/TelegramMessenger/Loom/blob/9f55be6c020e6c62442d9d5108457d481fd8d9e2/rust/tools/proof/preview/driver.swift#L87-L209) define the reply formats. Counts below are for the default run.

| Editor command | Replies | Swift source and result |
| --- | ---: | --- |
| PAL | 2 | `EditorWindowPortable.swift` palette colors and sorted chrome keys for both themes |
| PH | 3,026 | `EditorDesignPalette.parseHex` RGB and alpha bits or rejection |
| FH | 3,000 | `EditorDesignPalette.formatHex` encoded color text |
| LP | 3,000 | `Value.literalPrefix` in `EditorWindowPortable.swift` with `Value.literal` from `DemoReplay.swift` |
| TR | 1,500 | `EditorTree.swift` rows, labels, flags, ancestors and retained selection across detachments |
| TM | 1,500 | `EditorTreeModel` reloads, offscreen checks and initial expansion |
| LB | 3,000 | `LibraryBrowser.swift` state and actions, plus list and document values from `LibraryBrowserDocument.swift` |

| Preview command | Replies | Swift source and result |
| --- | ---: | --- |
| DD | 3,000 | Swift `String(Double)` and `DemoReplay.swift` value literals |
| V | 3,000 | `PreviewVariants.swift` candidates, edits, skins, scenario settings and errors |
| DV | 11 | `LoomPreviewSheet.decodeVariants` count or error |
| TL | 300 | `LoomPreviewSheet.tileLabel` labels and dimensions |
| RP | 1,000 | `LoomPreviewSheet.variantReports` with row changes from `ElementDiff.swift` |
| AS | 1,001 | `LoomPreviewSheet.assemble` captures in order, prior sizes, reports, image data and file output |
| SL | 3,002 | `PreviewSheetLayout.swift` dimensions, both sets of frames, containment and intersections |
| SF | 3,000 | `PreviewSheetLayout.fits` after earlier tiles |
| EV | 3,000 | `PreviewPaneModel.swift` event log after each change, including limits and redaction |
| SS | 3,000 | `LoomPreviewSessionState` transitions and state after each operation |
| SY | 3,000 | `LoomPreviewSymbol.parse` name, size and color or rejection |

Each XZ stream stores the Swift revision, comparison name and SHA-256 of the ordered commands on line one, the sheet bytes in hex on line two (empty for the editor), then every Swift reply including its final LF. The two files hold 38,342 replies in 677,672 bytes. Replaying a different command stream fails before comparison.

One `AS` command writes a file. The recording uses `@sheet.png@` in place of its output path in the command digest and the corresponding `png` field. Replay puts the actual path back before comparing the full Rust reply. The composition callback returns five synthetic bytes `70 6e 67 00 01` for this file. The comparison checks the file contents separately and clears the destination before each write.
