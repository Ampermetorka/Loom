from pathlib import Path
import tempfile
import subprocess as sp
from replay import root, source, base, harness, block
groups = root / "v2/paint/groups.rs"

def assemble(s, g):
    head = harness(s).split("pub fn run()")[0]
    head = head.replace("struct Cache {", "struct Cache { targets:usize, rasters:usize, spare_scenes:Vec<Scene>,")
    raster = block(g,"raster")
    raster = raster[raster.index("let mut scene ="):raster.rindex("\n    }")]
    isolate = block(g,"isolate")
    store = isolate[isolate.index("if let Some(key) = owned_key"):isolate.index("(content, mask, own_uv(target))")]
    test = Path("checks/order.rs").read_text().replace("RASTER_BODY",raster).replace("STORE_BODY",store)
    return head+test+"\n}\nfn main(){v2::stress();}\n"

if __name__=="__main__":
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)
        (p / "budget.rs").write_text((root / "budget.rs").read_text())
        results = []
        for name in ("before","after"):
            def read(f):
                if name=="after": return f.read_text()
                return sp.check_output(["git","show",base+":"+str(f)],text=True)
            rust=assemble(read(source),read(groups))
            (p/"main.rs").write_text(rust)
            sp.run(["rustc","--edition=2024","-O",str(p/"main.rs"),"-o",str(p/name)], check=True)
            line=sp.check_output([str(p/name)],text=True).strip()
            print(name,line,flush=True)
            results.append(line.split(" created=")[0])
        assert results[0]==results[1]
