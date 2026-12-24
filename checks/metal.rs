
#[test]
fn replay_private_render_targets() {
    let case = std::env::var("LOOM_CASE").unwrap_or_default();
    let (width, height, masked, depth, siblings): (u32, u32, bool, usize, usize) = match case.as_str() {
        "flat" => (1152, 576, true, 0, 1),
        "nested" => (1152, 576, true, 1, 1),
        "deep" => (1152, 576, true, 6, 1),
        "siblings" => (1152, 576, true, 1, 2),
        "unmasked" => (2310, 292, false, 6, 1),
        "portrait" => (1040, 2720, true, 1, 1),
        _ => return,
    };
    let mut warm = surface(width, height);
    let bounds = [0., 0., width as f32, height as f32];
    let mut digest = std::hash::DefaultHasher::new();
    let mut peak = 0;
    for step in 0..240 {
        let marker = [(step * 8 % (width - 16)) as f32, 0., 16., 16.];
        let mut list = List::new();
        list.quad(bounds, WHITE);
        let group = |list: &mut List, levels: usize, color: u32, accent: u32| {
            for _ in 0..levels {
                list.push(9, &[F(if levels == 1 { 0.5 } else { 0.875 })]);
            }
            list.quad(bounds, color);
            list.quad(marker, accent);
            for _ in 0..levels { list.push(10, &[]); }
        };
        if masked {
            list.push(66, &[]);
            if siblings == 1 { group(&mut list, depth, WHITE, BLUE); }
            else { list.quad(bounds, WHITE); }
            list.push(67, &[]);
        }
        if siblings == 1 { group(&mut list, if masked { depth } else { depth + 1 }, RED, BLUE); }
        else {
            group(&mut list, depth, RED, GREEN);
            group(&mut list, depth, BLUE, GREEN);
        }
        if masked { list.push(68, &[]); }
        let pixels = warm.read(&list.finish()).unwrap();
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        std::hash::Hasher::write(&mut digest, &pixels);
        let (held, pooled) = warm.cache.target_bytes();
        peak = peak.max(held + pooled);
    }
    println!("METAL case={case} targets={} peak_target_bytes={peak} digest={}", warm.cache.targets, std::hash::Hasher::finish(&digest));
}
