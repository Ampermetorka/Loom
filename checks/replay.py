from pathlib import Path
import subprocess as sp
import tempfile
import re

root = Path("Devkit/gpui/src")
source = root / "v2/paint/cache.rs"
base = "385b8bf8f3cff3a69161de0e963dbdbceae35b9e"

def block(s, name):
    start = re.search(r"^    (?:pub\([^)]*\) )?fn " + name + r"\(", s, re.M).start()
    return s[start:s.index("\n    }", start) + 6]

def harness(s):
    prelude = """
#![allow(dead_code)]
mod budget;
mod v2 {
use crate::budget;
use std::collections::HashMap;
type GpuTexture = usize;
const PAGE: u32 = 2048;
#[derive(Default)]
struct Cache {
    layers: HashMap<Vec<u8>, Layer>,
    pool: HashMap<(u32, u32), Vec<(Option<GpuTexture>, u64)>>,
    large_sizes: HashMap<(u32, u32), (u64, u64)>,
    transient: Vec<Layer>,
    recycled: Vec<((u32, u32), GpuTexture, bool)>,
    pool_bytes: usize,
    layer_bytes: usize,
    pool_budget: usize,
    layer_budget: usize,
    frame: u64,
    created: usize,
    live: Vec<usize>,
}
"""
    prelude += s[s.index("struct FrameUse {"):s.index("struct SizedTarget {")]
    prelude += s[s.index("fn texture_bytes("):s.index("fn keep_exact(")]
    prelude += "\nimpl Cache {\n"
    names = "take_replaced take_target take make_room layer_size drop_spares target_bytes pool_budget layer_budget return_target store_layer".split()
    if "fn pass_start(" in s:
        names += ["pass_start", "end_pass", "recycle_after_pass"]
    else:
        names += ["store_transient_layer"]
        prelude += """
    fn pass_start(&self) -> usize { 0 }
    fn end_pass(&mut self, _: usize) {}
    fn recycle_after_pass(&mut self, size: (u32,u32), tex: usize, mask: Option<usize>) {
        self.store_transient_layer(size, tex, mask);
    }
"""
    prelude += "\n".join(block(s, name) for name in names)
    return prelude + """
    fn frame_end(&mut self) {
        for (_, layer) in self.layers.extract_if(|_, l| !l.usage.used).collect::<Vec<_>>() {
            self.layer_bytes -= Self::layer_size(&layer);
            self.return_target(layer.size, Some(layer.content), false);
            if let Some(mask) = layer.mask {
                self.return_target(layer.size, Some(mask), false);
            }
        }
        for layer in std::mem::take(&mut self.transient) {
            for texture in [Some(layer.content), layer.mask].into_iter().flatten() {
                self.return_target(layer.size, Some(texture), true);
            }
        }
        assert!(self.recycled.is_empty());
    }
    fn pass(&mut self, dims: (u32,u32), depth: usize, siblings: usize, order: u32) -> usize {
        let start = self.pass_start();
        let live = self.live.len();
        if depth > 0 {
            for _ in 0..siblings {
                let child = self.pass(dims, depth-1, 1, 0);
                self.recycle_after_pass(dims, child, None);
            }
        }
        let target = self.take_replaced(dims, order).or_else(|| self.take(dims))
            .unwrap_or_else(|| {self.created += 1; self.created});
        assert!(!self.live.contains(&target));
        self.live.truncate(live);
        self.end_pass(start);
        self.live.push(target);
        target
    }
}
pub fn run() {
    for (depth, siblings, masked, old, new) in [
        (0,1,true,4,2), (1,1,true,6,3), (6,1,true,16,4),
        (1,2,true,6,4), (6,1,false,7,3)
    ] {
        let dims = if masked { (1156, 580) } else { (2314, 296) };
        let mut c = Cache {
            pool_budget: budget::pool_budget(1152,576),
            layer_budget: budget::layer_budget(1152,576),
            ..Default::default()
        };
        let mut peak = 0;
        for i in 1..=240u64 {
            c.frame = i;
            for l in c.layers.values_mut() { l.usage.begin(); }
            let color = c.pass(dims, depth, siblings, 1);
            let mask = masked.then(|| c.pass(dims, if siblings == 1 { depth } else { 0 }, 1, 0));
            c.store_layer(i.to_le_bytes().to_vec(), dims, false, color, mask, false, 1);
            c.live.clear();
            c.frame_end();
            let (layers, pool) = c.target_bytes();
            peak = peak.max(layers + pool);
            assert_eq!(layers + pool, c.created * texture_bytes(dims));
        }
        assert_eq!(c.created, if cfg!(candidate) {new} else {old});
        assert!(c.take_replaced(dims, 1).is_none());
        for l in c.layers.values_mut() { l.usage.begin(); }
        assert!(c.take_replaced(dims, 0).is_none());
        assert!(c.take_replaced(dims, 2).is_none());
        assert!(c.take_replaced((dims.0 + 1,dims.1), 1).is_none());
        println!("depth={depth} siblings={siblings} masked={masked} allocated={} retained={} bytes={peak}", c.created, peak / texture_bytes(dims));
    }
}
}
fn main() { v2::run(); }
"""

if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)
        (p / "budget.rs").write_text((root / "budget.rs").read_text())
        for name, s in [("before", sp.check_output(["git","show",base+":"+str(source)],text=True)), ("after",source.read_text())]:
            (p / "main.rs").write_text(harness(s))
            sp.run(["rustc","--edition=2024","-O","--cfg","candidate" if name=="after" else "baseline",str(p/"main.rs"),"-o",str(p/name)], check=True)
            print(name, flush=True)
            sp.run([str(p/name)], check=True)
