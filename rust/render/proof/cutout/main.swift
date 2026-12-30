import CLoomHost
import Foundation
import LoomCore
@testable import LoomRenderer

let args=CommandLine.arguments
let index=Int(args[1])!
let mode=["sourceOut","destinationOut","copy"][index%3]
let captured=loom_host_capture(args[2],96,72,Float(args[3])!,{_,_,scale,_ in
    var canvas=Canvas()
    canvas.scale=Double(scale)
    let region=canvas.t.area(CGRect(x:0,y:0,width:96,height:72))
    precondition(canvas.grouped(region,clears:true){
        canvas.fill(CGRect(x:0,y:0,width:96,height:72), Ink(rgba:0x004488ff))
        canvas.fill(CGRect(x:5,y:8,width:41,height:50),Radii(9),Ink(rgba:0xffbb55ff))
        let bounds=CGRect(x:18.5,y:12.25,width:59,height:44)
        func cut(_ parent:Canvas){
            let inside=parent.moved(0,0,opacity:index>=3 ? 0.42 : 1)
            func draw(_ c:Canvas){
                c.fill(bounds,Radii(14),Ink(rgba:0x5511eeee))
            }
            let drawn=inside.grouped(inside.t.area(bounds),clears:true){
                draw(mode=="destinationOut" ? inside : inside.opaque(1))
                return inside.finish(mode=="sourceOut" ? .outside : .erase)
            }
            precondition(drawn)
            if mode=="copy" {draw(inside)}
        }
        if index>=6 {canvas.clipping(CGRect(x:9,y:5,width:54,height:56),Radii(20),cut)}
        else {cut(canvas)}
        return canvas.finish(.over)
    })
},{_,_,_,_,_,_ in},{_,_,_,_,_,_ in},{_,_,_ in},{_ in false})
precondition(captured)
