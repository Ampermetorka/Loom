pub fn read(recording: &[u8], source: &str) -> String {
    let payload = recording.strip_prefix(source.as_bytes()).expect("the Swift revision and the runs of the recording");
    let (size, compressed) = payload.split_at(4);
    let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
    assert!(size <= 1 << 20);
    let bytes = loom_wire_bytes::inflate_zlib(compressed, size).expect("the recorded answers");
    String::from_utf8(bytes).expect("the recorded text")
}
