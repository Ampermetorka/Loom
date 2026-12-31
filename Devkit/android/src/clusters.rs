fn is_cluster_extender(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
            | 0x200D
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

pub fn cluster_boundaries(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 0)];
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    let mut u16_pos = 0;
    while i < chars.len() {
        let (_, first) = chars[i];
        u16_pos += first.len_utf16();
        i += 1;
        if is_regional_indicator(first) && i < chars.len() && is_regional_indicator(chars[i].1) {
            u16_pos += chars[i].1.len_utf16();
            i += 1;
        }
        while i < chars.len() {
            let next = chars[i].1;
            if next == '\u{200D}' {
                u16_pos += next.len_utf16();
                i += 1;
                if i < chars.len() {
                    u16_pos += chars[i].1.len_utf16();
                    i += 1;
                }
            } else if is_cluster_extender(next) {
                u16_pos += next.len_utf16();
                i += 1;
            } else {
                break;
            }
        }
        let byte_end = if i < chars.len() {
            chars[i].0
        } else {
            text.len()
        };
        out.push((byte_end, u16_pos));
    }
    out
}

pub fn snap_cluster_byte(text: &str, target_u16: usize, round_up: bool) -> (usize, usize) {
    let bounds = cluster_boundaries(text);
    for window in bounds.windows(2) {
        let (b0, u0) = window[0];
        let (b1, u1) = window[1];
        if target_u16 <= u0 {
            return (b0, u0);
        }
        if target_u16 < u1 {
            return if round_up { (b1, u1) } else { (b0, u0) };
        }
    }
    *bounds.last().unwrap_or(&(0, 0))
}
