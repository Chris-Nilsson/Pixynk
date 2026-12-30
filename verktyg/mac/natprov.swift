// Riskprov för Mac-versionen (etapp 0): anslut en nätverksmapp utan fönster.
// Argument: adress, och valfritt användare och lösenord. Utan dem används
// det som finns i Nyckelhanteraren.

import Foundation
import NetFS

let a = CommandLine.arguments
let val = NSMutableDictionary()
val[kNAUIOptionKey] = kNAUIOptionNoUI
var platser: Unmanaged<CFArray>?
let svar = NetFSMountURLSync(
    URL(string: a[1])! as CFURL, nil,
    a.count > 2 ? a[2] as CFString : nil, a.count > 3 ? a[3] as CFString : nil,
    val, nil, &platser)
let var_ = (platser?.takeRetainedValue() as? [String]) ?? []
print("NetFS: \(svar) \(svar > 0 ? String(cString: strerror(svar)) : ""), ansluten som: \(var_)")
