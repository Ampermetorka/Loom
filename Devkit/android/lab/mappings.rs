use std::{collections::BTreeMap, io::BufRead};

fn group(line: &str) -> &'static str {
    [
        ("/fonts/", "fonts"), ("[anon:scudo", "scudo"), ("[anon:libc_malloc", "libc_malloc"),
        ("[stack", "stacks"), ("[anon:stack", "stacks"), ("libTelegram.so", "telegram"),
        ("libloomhost.so", "loom"), ("libswift", "swift"), ("libFoundation", "foundation"),
        ("/dev/mali", "mali"), ("dalvik", "dalvik"), (".apk", "apk"), (".so", "other_libs"),
        (".loomb", "documents"), (".ttf", "fonts"), (".otf", "fonts"), (".db", "database"),
        (".sqlite", "database"), ("dmabuf", "dmabuf"), ("jit-cache", "jit"),
    ].into_iter().find_map(|(pattern, key)| line.contains(pattern).then_some(key)).unwrap_or_else(|| {
        let name = line.trim_end().trim_end_matches(" (deleted)");
        match name.rsplit_once('.') {
            Some((_, "art")) => "art",
            Some((_, "jar")) => "jar",
            Some((_, "dex")) => "dex",
            _ => "other",
        }
    })
}

pub(super) fn read(mut file: impl BufRead) -> Option<[BTreeMap<&'static str, u64>; 3]> {
    let mut line = String::new();
    let mut counts = [BTreeMap::new(), BTreeMap::new(), BTreeMap::new()];
    let mut current = "other";
    loop {
        line.clear();
        if file.read_line(&mut line).ok()? == 0 {
            if counts[0].is_empty() { return None; }
            for key in ["fonts", "stacks", "scudo", "libc_malloc"] {
                counts[0].entry(key).or_default();
            }
            return Some(counts);
        }
        let mut fields = line.split_whitespace();
        let index = match fields.next()? {
            "Rss:" => 0,
            "Pss:" => 1,
            "Private_Dirty:" => 2,
            first => {
                if first.contains('-') && first.as_bytes()[0].is_ascii_hexdigit() {
                    current = group(&line);
                }
                continue;
            }
        };
        let kib = fields.next()?.parse::<u64>().ok()?;
        *counts[index].entry(current).or_default() += kib;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_group_per_mapping_and_stat() {
        let data = b"1000-2000 r--p /app/libTelegram.so\nRss: 40 kB\nPss: 27 kB\nPss_Dirty: 20 kB\nPrivate_Dirty: 12 kB\n2000-3000 rw-p /app/libTelegram.so\nRss: 4 kB\nPss: 4 kB\nPrivate_Dirty: 4 kB\na000-b000 rw-p /data/db.sqlite-wal\nRss: 8 kB\nPss: 6 kB\nPrivate_Dirty: 5 kB\n";
        let [rss, pss, dirty] = super::read(data.as_slice()).unwrap();
        assert_eq!([rss["telegram"], pss["telegram"], dirty["telegram"]], [44, 31, 16]);
        assert_eq!([rss["database"], pss["database"], dirty["database"]], [8, 6, 5]);
        assert_eq!(rss.values().sum::<u64>(), 52);
        assert!(super::read(b"".as_slice()).is_none());
        assert!(super::read(b"Rss: missing kB\n".as_slice()).is_none());
    }
}
