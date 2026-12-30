import argparse
import base64
import gzip
import os
from pathlib import Path
import random
import struct
import subprocess
import time
import zlib

parser = argparse.ArgumentParser(description="Compare parsed fields, pixels, atlases, clips and exact Swift refusals.")
parser.add_argument("out", type=Path)
parser.add_argument("--seed", type=int, default=401)
parser.add_argument("--iterations", type=int, default=4096)
parser.add_argument("--seconds", type=int)
parser.add_argument("--first", type=int, default=0)
parser.add_argument("--save-inputs", type=Path)
parser.add_argument("--replay", type=Path)
args = parser.parse_args()
out = args.out.resolve()
pkg = Path(__file__).resolve().parent
suffix = ".exe" if os.name=="nt" else ""
swift = out/("swift-reference"+suffix)
border = out/"border"/("swift-reference"+suffix)
rust = out/"target/release/examples"/("aseprite_compare"+suffix)
if not args.replay:
    subprocess.run(["cargo","build","-j","6","--release","--manifest-path",pkg/"Cargo.toml","--example","aseprite_compare","--target-dir",out/"target"],check=True)
else:
    rust = out/("rust-reference"+suffix)
archive = None
compared = accepted = 0
print("through the border too" if border.exists() else "no border program in the folder: the crate alone")

def compare(inputs):
    global compared, accepted, archive
    rows = b"".join(base64.b64encode(d)+b"\n" for d in inputs)
    if args.save_inputs:
        if archive is None:
            archive = gzip.open(args.save_inputs,"wb")
        archive.write(rows)
    try:
        reference = subprocess.check_output([swift],input=rows).splitlines()
        candidate = subprocess.check_output([rust],input=b"".join(d.hex().encode()+b"\n" for d in inputs))
    except subprocess.CalledProcessError:
        (out/"failed-batch.txt").write_bytes(rows)
        raise
    if len(reference)!=len(inputs):
        raise RuntimeError("incomplete Swift result")
    if border.exists() and subprocess.check_output([border],input=rows).splitlines()!=reference:
        (out/"failed-batch.txt").write_bytes(rows)
        raise SystemExit(f"the border differs from the old Swift reader after case {compared}, batch saved in {out}")
    offset = 0
    for data, row in zip(inputs,reference):
        size, = struct.unpack_from("<Q",candidate,offset)
        offset += 8
        actual = candidate[offset:offset+size]
        expected = base64.b64decode(row,validate=True)
        if actual!=expected or len(actual)!=size:
            (out/"difference.aseprite").write_bytes(data)
            (out/"swift.bytes").write_bytes(expected)
            (out/"rust.bytes").write_bytes(actual)
            pos = next((i for i,(a,b) in enumerate(zip(actual,expected)) if a!=b), min(len(expected),len(actual)))
            raise SystemExit(f"case {compared} differs at byte {pos}, saved in {out}")
        offset += size
        compared += 1
        if len(expected)>=4 and struct.unpack_from("<I",expected)[0]+4!=len(expected):
            accepted += 1
    if offset!=len(candidate):
        raise RuntimeError("extra Rust output")

def chunk(kind, data):
    return struct.pack("<IH",len(data)+6,kind)+data

def layer(name, kind=0, level=0, blend=0, opacity=255):
    return chunk(0x2004,struct.pack("<6HB3xH",1,kind,level,0,0,blend,opacity,len(name))+name)

def cel(index,pixels,kind=0,alpha=255):
    head = struct.pack("<HhhBHh5xHH",index,0,0,alpha,kind,0,8,4)
    return chunk(0x2005,head+(zlib.compress(pixels) if kind==2 else pixels))

def document(chunks, depth=32):
    content = b"".join(chunks)
    return (struct.pack("<I5HI110x",144+len(content),0xa5e0,1,8,4,depth,3)
            +struct.pack("<IHHH2xI",16+len(content),0xf1fa,len(chunks),123,len(chunks))+content)

def animation(frames, depth):
    content = b"".join(struct.pack("<IHHH2xI",16+len(b"".join(chunks)),0xf1fa,len(chunks),123,len(chunks))+b"".join(chunks) for chunks in frames)
    return struct.pack("<I5HI110x",128+len(content),0xa5e0,len(frames),8,4,depth,3)+content

def fixtures():
    for path in sorted((pkg.parents[1]/"Tests/Fixtures/aseprite").glob("*.aseprite")):
        data = path.read_bytes()
        yield data
        for i in range(0,len(data),3):
            yield struct.pack("<I",max(4,i))+data[4:i]
    rng = random.Random(413)
    for depth in (8,16,32):
        palette = [chunk(0x2019,struct.pack("<III8x",256,0,255)+b"".join(b"\0\0"+rng.randbytes(4) for _ in range(256)))] if depth==8 else []
        for mode in range(21):
            for opacity in (0,113,255):
                a = rng.randbytes(32*depth//8)
                b = rng.randbytes(32*depth//8)
                yield document(palette+[layer(b"a"),layer(b"b",blend=mode,opacity=opacity),cel(0,a),cel(1,b,2,211)],depth)
                yield document(palette+[layer(b"a"),layer(b"group",1,blend=mode,opacity=opacity),layer(b"b",level=1),cel(0,a),cel(2,b,2)],depth)
    groups = random.Random(414)
    for depth in (16,32):
        for mode in (0,1,9):
            full = groups.randbytes(32*depth//8)
            half = bytes(16*depth//8)+groups.randbytes(16*depth//8)
            layers = [layer(b"one",1,opacity=200),layer(b"a",level=1),layer(b"two",1,blend=mode,opacity=113),layer(b"b",level=1)]
            yield animation([layers+[cel(1,full),cel(3,half)],[cel(3,half[::-1])]],depth)
    mark = b"\xef\xbb\xbf"
    def tag(name, to):
        return chunk(0x2018,struct.pack("<H8xHHBH10xH",1,0,to,0,0,len(name))+name)
    def named(name, count=2):
        return chunk(0x2022,struct.pack("<IIIH",count,0,0,len(name))+name+bytes(20*count))
    for name in (mark, mark+b"n", b"n"+mark+b"m", mark+mark+b"n", mark+mark, b"n"+mark):
        yield document([layer(name),cel(0,bytes(128))])
        yield document([layer(name),cel(0,bytes(128)),tag(name,0)])
        yield document([layer(b"a"),cel(0,bytes(128)),tag(name,5)])
        yield document([layer(b"a"),cel(0,bytes(128)),named(name)])
        yield document([named(name),named(b"other",3),named(name,1),named(b"",2),named(b"",1)])
    for n in (0,1,2,3,4,4096,4097,0xffffffff):
        yield document([chunk(0x2022,struct.pack("<IIIH",n,3,0,1)+b"s"+bytes(44))])

def batches(source):
    batch = []
    for data in source:
        batch.append(data)
        if len(batch)==32:
            compare(batch)
            batch = []
    if batch:
        compare(batch)

if args.replay:
    with gzip.open(args.replay,"rb") as stream:
        if args.save_inputs and args.save_inputs.exists() and args.replay.samefile(args.save_inputs):
            parser.error("--replay and --save-inputs must be different files")
        batches(base64.b64decode(line.strip(),validate=True) for line in stream)
else:
    batches(fixtures())
    index = args.first
    start = last = time.monotonic()
    while True:
        if args.seconds is None:
            count = min(32,args.first+args.iterations-index)
            if count<=0:
                break
        elif time.monotonic()-start>=args.seconds:
            break
        else:
            count = 32
        rows = subprocess.check_output([swift,str(args.seed),str(index),str(count)]).splitlines()
        if len(rows)!=count:
            raise RuntimeError("incomplete generator output")
        compare([base64.b64decode(row,validate=True) for row in rows])
        index += count
        now = time.monotonic()
        if now-last>=60:
            print(f"{now-start:.1f}s seed {args.seed} next {index}, {compared} comparisons",flush=True)
            last = now
    print(f"{time.monotonic()-start:.1f}s seed {args.seed}, iterations [{args.first}, {index})")
if archive:
    archive.close()
if not compared:
    raise SystemExit("no cases compared")
print(f"{compared} comparisons, {accepted} parsed, {compared-accepted} refused, zero differences")
