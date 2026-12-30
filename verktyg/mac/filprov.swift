// Riskprov för Mac-versionen (etapp 0). Arbetar bara i mappen som anges, som
// ska vara tom eller saknas, med påhittade filer.
//
// Frågan: hur flyttar man en fil utan att någonsin skriva över en annan, även
// på en nätverksmapp?

import Darwin
import Foundation

let rot = CommandLine.arguments[1]
let varv = CommandLine.arguments.count > 2 ? Int(CommandLine.arguments[2])! : 200

func p(_ namn: String) -> String { rot + "/" + namn }
func fel(_ svar: Int32) -> String { svar == 0 ? "OK" : "fel \(errno) \(String(cString: strerror(errno)))" }

func skriv(_ namn: String, _ text: String) {
    let f = open(p(namn), O_CREAT | O_EXCL | O_WRONLY, 0o644)
    precondition(f >= 0, "kunde inte skapa \(namn): \(errno)")
    _ = text.withCString { write(f, $0, strlen($0)) }
    close(f)
}

func las(_ namn: String) -> String {
    let f = open(p(namn), O_RDONLY)
    if f < 0 { return "saknas" }
    defer { close(f) }
    var b = [UInt8](repeating: 0, count: 200)
    let n = read(f, &b, 200)
    return n < 0 ? "läsfel" : String(decoding: b[0..<n], as: UTF8.self)
}

func finns(_ namn: String) -> Bool {
    var s = stat()
    return lstat(p(namn), &s) == 0
}

setvbuf(stdout, nil, _IONBF, 0)
print("skapa mappen: \(fel(mkdir(rot, 0o755)))")
print("mapp: \(rot)")

// Filsystemet, och om disken går att känna igen.
var fs = statfs()
statfs(rot, &fs)
let typ = withUnsafePointer(to: &fs.f_fstypename) {
    $0.withMemoryRebound(to: CChar.self, capacity: 16) { String(cString: $0) }
}
print("filsystem: \(typ), lokal: \(fs.f_flags & UInt32(MNT_LOCAL) != 0)")
let v = try? URL(fileURLWithPath: rot).resourceValues(forKeys: [
    .volumeUUIDStringKey, .volumeSupportsExclusiveRenamingKey, .volumeSupportsCaseSensitiveNamesKey,
    .volumeSupportsHardLinksKey, .volumeNameKey,
])
print("volym-UUID: \(v?.volumeUUIDString == nil ? "saknas" : "finns")")
print("säger sig klara flytt utan överskrivning: \(String(describing: v?.volumeSupportsExclusiveRenaming))")
print("skiljer stora och små: \(String(describing: v?.volumeSupportsCaseSensitiveNames))")

// 1. Apples egen flytt utan överskrivning.
skriv("a1", "A")
print("RENAME_EXCL till ledig plats: \(fel(renamex_np(p("a1"), p("b1"), UInt32(RENAME_EXCL))))")
skriv("a2", "A")
skriv("b2", "B")
print("RENAME_EXCL till upptagen plats: \(fel(renamex_np(p("a2"), p("b2"), UInt32(RENAME_EXCL)))), målet: \(las("b2"))")

// 2. Hård länk och sedan ta bort den gamla.
skriv("a3", "A")
print("link till ledig plats: \(fel(link(p("a3"), p("b3"))))")
skriv("a4", "A")
skriv("b4", "B")
print("link till upptagen plats: \(fel(link(p("a4"), p("b4")))), målet: \(las("b4"))")

// 3. Vanlig rename skriver över. Bekräftar att skyddet behövs.
skriv("a5", "A")
skriv("b5", "B")
print("vanlig rename till upptagen plats: \(fel(rename(p("a5"), p("b5")))), målet: \(las("b5"))")

// 4. En platshållare som skapas med O_EXCL, och en flytt över den.
func platshallare(_ fran: String, _ till: String) -> Int32 {
    let f = open(p(till), O_CREAT | O_EXCL | O_WRONLY, 0o644)
    if f < 0 { return -1 }
    close(f)
    return rename(p(fran), p(till))
}
skriv("a6", "A")
print("platshållare till ledig plats: \(fel(platshallare("a6", "b6"))), målet: \(las("b6"))")
skriv("a7", "A")
skriv("b7", "B")
print("platshållare till upptagen plats: \(fel(platshallare("a7", "b7"))), målet: \(las("b7"))")

// 5. En ny egen mapp går bara att skapa en gång.
print("mkdir, ny: \(fel(mkdir(p("korg"), 0o755))), igen: \(fel(mkdir(p("korg"), 0o755)))")
skriv("a8", "A")
print("flytt in i den nya mappen: \(fel(rename(p("a8"), p("korg/a8")))), målet: \(las("korg/a8"))")

// 6. Två trådar vill till samma plats. Ingen fil får försvinna.
func kapplopning(_ namn: String, _ flytt: @escaping (String, String) -> Int32) {
    var forlorade = 0
    var bada = 0
    for i in 0..<varv {
        let (x, y, m) = ("x\(i)", "y\(i)", "m\(i)")
        skriv(x, "X")
        skriv(y, "Y")
        var svar: [Int32] = [9, 9]
        let las_ = NSLock()
        DispatchQueue.concurrentPerform(iterations: 2) { t in
            let s = flytt(t == 0 ? x : y, m)
            las_.lock()
            svar[t] = s
            las_.unlock()
        }
        if svar[0] == 0 && svar[1] == 0 { bada += 1 }
        let kvar = [las(x), las(y), las(m)]
        if !kvar.contains("X") || !kvar.contains("Y") { forlorade += 1 }
        for n in [x, y, m] { unlink(p(n)) }
    }
    print("kapplöpning \(namn): \(varv) varv, förlorade filer: \(forlorade), båda sa OK: \(bada)")
}
if renamex_np(p("b1"), p("b1x"), UInt32(RENAME_EXCL)) == 0 {
    kapplopning("RENAME_EXCL") { renamex_np(p($0), p($1), UInt32(RENAME_EXCL)) }
}
kapplopning("platshållare", platshallare)
kapplopning("vanlig rename") { rename(p($0), p($1)) }

// 7. Läsning förbi minnet, och ledigt utrymme.
let f = open(p("b6"), O_RDONLY)
print("F_NOCACHE: \(fel(fcntl(f, F_NOCACHE, 1) == -1 ? -1 : 0))")
close(f)
print("ledigt utrymme går att läsa: \(UInt64(fs.f_bavail) * UInt64(fs.f_bsize) > 0)")

// 8. Namn med prickar: skriv uppdelat, läs tillbaka sammansatt.
skriv("A\u{30a}r.txt", "NFD")
print("Å skrivet uppdelat, hittas sammansatt: \(finns("\u{c5}r.txt"))")
