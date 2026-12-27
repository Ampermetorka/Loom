import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import tempfile


PAGES={
    "clean":'VStack { Text("Title") Text("More") }',
    "spacing":'VStack(spacing: 11) { Rect().width(30).height(30) HStack(spacing: 7.5) { Rect().width(30).height(30) } }',
    "target":'HStack { Button("") { emit("a") }.frame(width: 18, height: 40).id("ok") Rect().width(23).height(60).onTap { emit("b") } Rect().width(9).height(9).onLongPress { emit("c") } Button("") { emit("d") }.frame(width: 12, height: 12).disabled(true) }',
    "overflow":'ZStack { Rect().width(900).height(40).id("wide") Rect().width(30).height(30).offset(x: -300).id("moved") }',
    "clipping":'VStack { Rect().width(300).height(90).id("inner") }.frame(width: 120, height: 40).clip(true).id("outer")',
    "scroll":'Scroll { VStack(spacing: 0) { for i in range(0, 40) key i { Rect().width(500).height(60).id("row-\\(i)") } } }.id("list").grow()',
    "strip":'ScrollView(.horizontal) { HStack { for i in range(0, 40) key i { Rect().width(90).height(20).onTap { emit("tap", i) } } } }.height(60)',
    "overlap":'VStack { Rect().width(80).height(50).id("one") Rect().width(80).height(50).offset(y: -30).id("two") }',
    "scaled":'VStack { Rect().width(80).height(50).scale(1.7).id("one") Rect().width(80).height(50).rotation(30).id("two") }',
    "alignment":'VStack(align: .leading) { Rect().width(80).height(50).id("one") Rect().width(80).height(50).offset(x: 5).id("two") Spacer() Rect().width(9).height(50) }',
    "contrast":'VStack { Text("a").color("#777") Text("b").color("#999").background("#ddd") Text("c").color(.secondary) Text("d").color("#ffffff80").background(.accent) Text("e").color("#888").font(.title) Text("f").color("#888").font(.largeTitle) }.background("#eef")',
    "fonts":"VStack { "+" ".join(f'Text("{w}").color("#888").fontSize({s}).fontWeight("{w}"){d}' for w in ("regular","semibold","bold","heavy") for s in (18,19,24) for d in ("",".monospaced()",'.fontDesign("rounded")','.monospaced("digits")'))+" }",
    "truncated":'VStack { Text("A title that is much too long for its narrow place").lineLimit(1).frame(width: 80) Text("Two lines are not enough for this sentence either").lineLimit(2).frame(width: 90).padding(8) Text("Fits").lineLimit(1) }',
    "field":'state name = ""\nTextField("Name", text: $name).fillWidth().padding(leading: 30)',
    "alternatives":'ViewThatFits { Rect().width(3000).height(10).id("wide") Rect().width(90).height(10).id("narrow") }',
    "hidden":'VStack { Rect().width(900).height(5).hidden(true) VStack { Rect().width(900).height(5) }.opacity(0) Text("") Rect().width(0).height(9) }',
    "many":'VStack(spacing: 0) { for i in range(0, 5200) key i { Rect().width(2).height(2) } }',
    "list":'ScrollView { List(spacing: 0) { for i in range(0, 100) key i { Rect().fill("#123456").frame(width: 50, height: 40).id("row-\\(i)") } } }.id("page")',
    "settled":'state extra = false\nVStack(spacing: 0) { Rect().height(extra ? 200 : 40).fillWidth().id("bar").onTap { extra = !extra } ScrollView { List(spacing: 0) { for i in range(0, 200) key i { Rect().fill("#123456").frame(width: 50, height: 40).id("row-\\(i)") } } }.id("page").grow() }',
    "tiles":'ScrollView { LazyGrid(columns: 3, spacing: 0) { for i in range(0, 200) key i { Rect().fill("#123456").frame(width: 50, height: 40).id("tile-\\(i)") } } }.id("page")',
    "cube":'component Side(title) { ZStack { Rect().frame(width: 160, height: 90) Text(title) }.frame(width: 160, height: 90) }\nVStack(spacing: 30) {\nZStack { Side(title: "a").offset(x: 12, y: 5) Side(title: "b").rotation(10) }.cube(["progress": 0.4, "direction": "right"])\nZStack { Side(title: "c") Side(title: "d").offset(x: 30) }.cube(["progress": 0]).offset(y: 7)\nZStack { Side(title: "e").scale(0.5) Side(title: "f").offset(x: 300) }.cube(["progress": 1])\n}.padding(40)',
    "states":'state wide = false\nmeta width = 300\nmeta height = 200\nVStack { if wide { Rect().width(700).height(20).id("bar") } Text(wide ? "wide" : "narrow") }',
    "broken":'VStack { Text("a" }',
    "unknown":'VStack { Nothing("a") }',
    "theme":'VStack { Text("a").color(.nonsense) Text("b").font(.nowhere) Text("c").color("accent") }',
    "parts":'import "./module.loom"\nVStack { Badge(online: false) Badge(online: true) Text(str(double(2))) }',
    "module":'func double(x) = x * 2\ncomponent Badge(online) { VStack { Text("a").color("#999") if online { Text("b").color("#999") } } }',
    "side":'import shop\nVStack { Text(shop.price(1)) }',
    "empty":'',
}
MOCKS={"settled":{"scenarios":{"taller":{"actions":[{"tap":"bar"}]},"back":{"actions":[{"tap":"bar"},{"tap":"bar"}]},"middle":{"actions":[{"scroll":3000}]},"end":{"actions":[{"scroll":9000}]},"returned":{"actions":[{"scroll":3000},{"scroll":0}]}}},"tiles":{"scenarios":{"middle":{"actions":[{"scroll":1200}]}}},"states":{"scenarios":{"wide":{"state":{"wide":True}},"small":{"width":120,"height":90,"theme":"dark"},"bad":{"state":{"missing":1}},"fails":{"actions":[{"tap":"nobody"}]}}}}
WRONG=[[],["clean.loom","clean.loom"],["nowhere.loom"],["clean.loom","--trust","app"],["clean.loom","--width"],["clean.loom","--width","wide"],["clean.loom","--width","0"],["clean.loom","--width","0.5"],["clean.loom","--width","4096.5"],["clean.loom","--width","nan"],["clean.loom","--width","inf"],["clean.loom","--inset","x"],["clean.loom","--inset","-1"],["clean.loom","--inset","1024.5"],["clean.loom","--scenario","absent"],["clean.loom","--width","300","--width","300"],["clean.loom","--fast"],["clean.loom","--profile","nowhere"],["clean.loom","--library","nowhere.json"],["clean.loom","--prelude","nowhere.loom"],["states.loom","--scenario","absent","--width","0"],["broken.loom","--scenario","absent"],["broken.loom","--width","0"],["broken.loom","--width","wide"]]
LIBRARIES={"side":{"name":"shop","functions":[{"name":"shop.price","parameters":["item"],"kind":"pure","access":"app"}]}}
SHAPES=[[],["--width","320"],["--width","1100","--inset","12"],["--inset","10.5"],["--width","90","--inset","50"]]


def scenarios(page):
    mock=page.with_suffix(".mock.json")
    if not mock.exists():
        return [None]
    return [None,*json.loads(mock.read_text(encoding="utf-8")).get("scenarios",{})]


def cases(folders,made):
    for name,source in PAGES.items():
        (made/f"{name}.loom").write_text(source,encoding="utf-8")
    for name,mock in MOCKS.items():
        (made/f"{name}.mock.json").write_text(json.dumps(mock),encoding="utf-8")
    for name,library in LIBRARIES.items():
        (made/f"{name}.libraries.json").write_text(json.dumps(library),encoding="utf-8")
    pages=sorted(p for folder in [made,*folders] for p in folder.rglob("*.loom") if not p.stem.endswith((".test",".mock")))
    for page in pages:
        for scenario in scenarios(page):
            for shape in SHAPES:
                for flags in ([],["--json"]):
                    yield [page,*shape,*(["--scenario",scenario] if scenario else []),*flags]
    for args in WRONG:
        yield args
        yield [*args,"--json"]


def compare(swift,rust,diff,folders):
    def run(program,args):
        done=subprocess.run([program,"validate",*args],capture_output=True,timeout=300,cwd=made)
        return done.returncode,done.stdout.decode(),done.stderr.decode()
    def judge(args):
        a,b=run(swift,args),run(rust,args)
        steady=a==b or all(run(swift,args)==a for _ in range(3))
        return args,a,b,steady
    total=equal=varied=findings=0
    with tempfile.TemporaryDirectory() as temp,diff.open("w",encoding="utf-8") as log,ThreadPoolExecutor(4) as pool:
        made=Path(temp).resolve()
        for args,a,b,steady in pool.map(judge,cases([f.resolve() for f in folders],made)):
            total+=1
            findings+=a[1].count('"rule"')
            equal+=a==b
            varied+=not steady
            if a!=b:
                print(json.dumps({"args":[str(v) for v in args],"steady":steady,"swift":a,"rust":b}),file=log,flush=True)
    print(f"{equal}/{total} identical validate transcripts, {varied} where four runs of Swift differ, {findings} findings")
    return equal+varied==total


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    for key in ("swift","rust","diff"):
        parser.add_argument(key,type=lambda raw: Path(raw).resolve())
    parser.add_argument("folders",type=Path,nargs="*")
    raise SystemExit(not compare(**vars(parser.parse_args())))
