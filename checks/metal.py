from pathlib import Path
import json
import os
import re
import shutil
import statistics
import subprocess as sp
import sys

tmp = Path(os.environ["RUNNER_TEMP"])
base = "385b8bf8f3cff3a69161de0e963dbdbceae35b9e"
files = [Path("src/v2") / p for p in ("paint/cache.rs", "paint/groups.rs", "tests.rs")]

def build():
    candidate = {p:p.read_bytes() for p in files}
    tests = Path("../../checks/metal.rs").read_bytes()
    try:
        for version in ["before", "after"]:
            for path in files:
                content = sp.check_output(["git", "show", base + ":Devkit/gpui/" + str(path)]) if version == "before" else candidate[path]
                path.write_bytes(content + (tests if path == files[-1] else b""))
            print("Building", version, flush=True)
            messages = sp.check_output(["cargo","test","--release","--locked","--lib","--no-run","--message-format=json-render-diagnostics"],text=True)
            items = [json.loads(line) for line in messages.splitlines() if line.startswith("{")]
            binaries = [m["executable"] for m in items if m.get("executable") and m.get("profile",{}).get("test")]
            assert len(binaries)==1, binaries
            shutil.copy2(binaries[0], tmp/version)
    finally:
        for path, data in candidate.items(): path.write_bytes(data)

def gradient():
    results=[]
    for version in ("before","after"):
        p=sp.run([tmp/version,"v2::tests::oversized_gradients_do_not_refuse_the_frame","--exact","--nocapture"],capture_output=True,text=True)
        print(version, p.stdout, p.stderr, flush=True)
        assert "running 1 test" in p.stdout
        failure=re.findall(r"at \(32,32\) expected [^\n]+",p.stderr+p.stdout)
        if p.returncode: assert failure
        results.append((p.returncode,failure))
    print("Gradient results on base and candidate:",results,flush=True)
    assert results[0]==results[1]

def measure():
    for scene in ["flat","nested","deep","siblings","unmasked","portrait"]:
        values={"before":[],"after":[]}
        digests=set()
        for version in ["before","after","after","before","before","after"]:
            p=sp.run(["/usr/bin/time","-l",tmp/version,"v2::tests::replay_private_render_targets","--exact","--nocapture","--test-threads=1"],env=dict(os.environ,LOOM_CASE=scene),text=True,capture_output=True)
            combined=p.stdout+p.stderr
            if p.returncode!=0 or "METAL case=" not in combined: raise RuntimeError(combined)
            line=re.search(r"METAL case=\S+ targets=(\d+) peak_target_bytes=(\d+) digest=(\d+)",combined)
            digests.add(line[3])
            def metric(name):
                m=re.search(r"(\d+)\s+"+name,combined)
                return int(m[1]) if m else None
            rss=metric("maximum resident set size")
            footprint=metric("peak memory footprint")
            if not rss or not footprint: print(p.stderr,flush=True)
            print(version,line[0],"rss",rss,"footprint",footprint,flush=True)
            values[version].append([int(line[1]),int(line[2]),rss,footprint])
        assert len(digests)==1, digests
        for label, rows in values.items():
            vals=[statistics.median(c) if all(x is not None for x in c) else None for c in zip(*rows)]
            print("MEDIANS",scene,label,"targets,target_bytes,rss,footprint",vals,flush=True)

if __name__=="__main__":
    {"build":build,"gradient":gradient,"measure":measure}[sys.argv[1]]()
