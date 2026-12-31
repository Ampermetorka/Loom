# Android host tests

Run from the Loom root with Rust 1.100.0. No Android SDK, device or graphics adapter is needed.

```sh
cargo +1.100.0 test --locked --manifest-path Devkit/android/test/compositing/Cargo.toml
```

They compile single files of the Android host: when the window may draw (`pacing`), how the app's files are unpacked (`unpacking`), the keyboard, where a cursor may stand in a cluster, and the memory mappings of the phone lab. The page itself is drawn by the renderer that Linux and Windows use, so its pictures are tested in `Devkit/gpui`.
