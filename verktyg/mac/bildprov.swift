// Riskprov för Mac-versionen (etapp 0): vad ImageIO och AVFoundation klarar.
// Läser bara filerna som anges.

import AVFoundation
import Foundation
import ImageIO

for sokvag in CommandLine.arguments.dropFirst() {
    let url = URL(fileURLWithPath: sokvag)
    let namn = url.lastPathComponent
    if ["mov", "mp4", "avi", "wmv", "3gp", "m4v"].contains(url.pathExtension.lowercased()) {
        let gen = AVAssetImageGenerator(asset: AVURLAsset(url: url))
        gen.appliesPreferredTrackTransform = true
        gen.requestedTimeToleranceAfter = .positiveInfinity
        let klar = DispatchSemaphore(value: 0)
        gen.generateCGImageAsynchronously(for: .zero) { bild, _, fel in
            if let bild {
                print("\(namn): film \(bild.width)x\(bild.height)")
            } else {
                print("\(namn): film kan inte visas: \(fel?.localizedDescription ?? "okänt")")
            }
            klar.signal()
        }
        klar.wait()
    } else if let data = try? Data(contentsOf: url),
        let kalla = CGImageSourceCreateWithData(data as CFData, nil),
        let bild = CGImageSourceCreateImageAtIndex(kalla, 0, nil)
    {
        print("\(namn): \(bild.width)x\(bild.height), \(bild.bitsPerComponent) bitar, profil \(bild.colorSpace?.name as String? ?? "egen eller ingen")")
    } else {
        print("\(namn): kan inte visas")
    }
}
