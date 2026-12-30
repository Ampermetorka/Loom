import CLoomHost
import Foundation
import LoomCore
@testable import LoomRenderer

let args=CommandLine.arguments
let index=Int(args[1])!
var source=VectorContent()
source.width=80
source.height=60
source.viewBox=[0,0,80,60]
var root=VectorNode()
root.verbCount=5
root.end=1
root.fill = .color(0xf76123ee)
source.verbs=[0,1,1,1,4]
source.points=[1,2,79,2,79,58,1,58]
if index<6 {
    var clip=VectorClip()
    clip.end=index==5 ? 0 : 1
    clip.userSpace=index%2==0
    root.clip=0
    var shape=VectorNode()
    shape.end=1
    shape.verbStart=5
    shape.pointStart=8
    shape.verbCount=index<2 ? 5 : 7
    if index<2 {
        source.verbs += [0,1,1,1,4]
        source.points += clip.userSpace ? [9,10,68,10,68,50,9,50] : [0.2,0.1,0.8,0.1,0.8,0.7,0.2,0.7]
    } else {
        source.verbs += [0,1,1,1,1,1,4]
        source.points += clip.userSpace ? [20,13,58,13,67,30,58,47,20,47,11,30] : [0.3,0.2,0.7,0.2,0.9,0.5,0.7,0.8,0.3,0.8,0.1,0.5]
    }
    if index==4 {
        source.transforms=[0.9,0,0,0.75,2,4]
        clip.transform=0
    }
    source.clipNodes=[shape]
    source.clips=[clip]
} else if index<9 {
    var g=VectorGradient()
    g.coords=index==6 ? [0,0,1,0] : index==7 ? [0,0,0,1] : [10,8,56,44]
    g.userSpace=index==8
    g.offsets=[0,0.375,1]
    g.colors=[0xaa33ddff,0x338877ff,0x1188eeff]
    source.gradients=[g]
    root.fill = .gradient(0)
} else if index<11 {
    root.fill = .none
    root.stroke = .color(0x99aa33ff)
    root.strokeWidth=2
    if index==10 {
        source.dashes=[5,2]
        root.dashCount=2
    }
} else {
    var group=VectorNode()
    group.group=true
    group.end=3
    group.opacity=0.5
    root.end=2
    var second=root
    second.end=3
    second.fill = .color(0xee1122ff)
    second.verbStart=5
    second.pointStart=8
    source.points += [16,8,72,8,72,45,16,45]
    source.verbs += [0,1,1,1,4]
    source.nodes=[group,root,second]
}
if source.nodes.isEmpty {source.nodes=[root]}
let vector=LoomVector(source)
let bytes=vector.encoded()
let verified=try LoomVector.decode(bytes)
try Data(bytes).write(to:URL(fileURLWithPath:"swift-shots/vector-"+String(index)+".bin"))
let captured=loom_host_capture(args[2],96,72,Float(args[3])!,{_,_,scale,_ in
    var canvas=Canvas()
    canvas.scale=Double(scale)
    canvas.fill(CGRect(x:0,y:0,width:96,height:72),Ink(rgba:0x263344ff))
    canvas.vector(verified,CGRect(x:8,y:6,width:80,height:60),current:Ink(rgba:0x339944ff),tint:nil)
},{_,_,_,_,_,_ in},{_,_,_,_,_,_ in},{_,_,_ in},{_ in false})
precondition(captured)
