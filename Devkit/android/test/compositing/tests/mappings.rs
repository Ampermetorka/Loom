#[path = "../../../lab/mappings.rs"]
mod mappings;

#[test]
fn jars_in_the_art_apex_are_not_runtime_images() {
    let data = b"1000-2000 r--p 00000000 07:01 10 /apex/com.android.art/javalib/core-oj.jar\nRss: 40 kB\nPss: 12 kB\nPrivate_Dirty: 4 kB\n\
                 2000-3000 r--p 00000000 07:01 11 /apex/com.android.art/javalib/arm64/boot.art\nRss: 80 kB\nPss: 32 kB\nPrivate_Dirty: 8 kB\n";
    let [rss, pss, dirty] = mappings::read(data.as_slice()).unwrap();
    assert_eq!([rss["art"], pss["art"], dirty["art"]], [80, 32, 8]);
    assert_eq!([rss["jar"], pss["jar"], dirty["jar"]], [40, 12, 4]);
}
