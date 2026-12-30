import CLoomHost
import Foundation
import LoomCore
@testable import LoomRenderer

let arguments = CommandLine.arguments
let modes = ["fit","aspect","fill","aspectFill","stretch","resize","center","original","aspectFit","slice 0","nine 4 -3 4 3","slice 0 3 0 3","slice -2 3","slice -8","slice 4 6 8","slice 3 2 4 4","nine 3,2,4,4","slice 14 2","slice 8","slice 60 70","nine 14 5 1 9","slice 0 0 12 4"]
if arguments.count == 1 {
    for i in 0..<2048 {
        var canvas = Canvas()
        canvas.scale = [1.0,1.5,2.0,3.0][i%4]
        let mode = LoomImagePlacement(modes[i%modes.count]) ?? .fit
        let area = CGRect(x: Double(i%13)/3, y: Double(i%23)/7, width: Double(i%55)+0.75, height: Double(i%61)+0.25)
        let size = CGSize(width: i%43, height: i%37)
        let parts = mode.parts(of:size,in:area,snapped:{canvas.snapped($0)})
        var row=[String]()
        for pair in parts {
            for rect in [pair.target,pair.picture] {
                for v in [rect.origin.x,rect.origin.y,rect.width,rect.height] { row.append(String(Double(v).bitPattern,radix:16)) }
            }
        }
        print(row.joined(separator:" "))
    }
} else {
    let mode = LoomImagePlacement(modes[Int(arguments[1])!]) ?? .fit
    var rgba=[UInt8]()
    for i in 0..<384 {rgba += [UInt8(truncatingIfNeeded:i*13),UInt8(i%24*11),UInt8(i/24*16),255]}
    var handle:UInt32=0
    let captured = loom_host_capture(arguments[2], 96, 72, Float(arguments[3])!, { _, _, scale, _ in
        if handle==0 {
            handle=loom_image_create()
            precondition(loom_image_show(handle,24,16,rgba,rgba.count))
        }
        var canvas=Canvas()
        canvas.scale=Double(scale)
        canvas.fill(CGRect(x:0,y:0,width:96,height:72),Ink(rgba:0x114477ff))
        let frame=CGRect(x:7.25,y:6.5,width:68.5,height:51.75)
        let parts=mode.parts(of:CGSize(width:24,height:16),in:frame,snapped:{canvas.snapped($0)})
        let radius=Radii(12)
        if mode.insets != nil {
            canvas.clipping(frame,radius) { c in
                for part in parts { _ = c.image(handle,part.target,picture:part.picture,Radii(),time:0,tint:nil) }
            }
        } else {
            _ = canvas.image(handle,frame,picture:parts[0].picture,radius,time:0,tint:nil)
        }
    },{_,_,_,_,_,_ in},{_,_,_,_,_,_ in},{_,_,_ in},{ _ in false })
    precondition(captured)
    loom_image_close(handle)
}
