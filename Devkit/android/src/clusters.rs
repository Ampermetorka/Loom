use unicode_segmentation::UnicodeSegmentation;

pub fn cluster_boundaries(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 0)];
    let (mut bytes, mut units) = (0, 0);
    for cluster in text.graphemes(true) {
        bytes += cluster.len();
        units += cluster.encode_utf16().count();
        out.push((bytes, units));
    }
    out
}

pub fn snap_cluster_byte(text: &str, target_u16: usize, round_up: bool) -> (usize, usize) {
    let bounds = cluster_boundaries(text);
    let next = bounds.partition_point(|&(_, end)| end < target_u16).min(bounds.len() - 1);
    if bounds[next].1 > target_u16 && !round_up { bounds[next - 1] } else { bounds[next] }
}
