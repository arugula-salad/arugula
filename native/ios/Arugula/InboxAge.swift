// How long an Inbox item has waited (Arugula #2119), as the web says it
// (web/src/shared/needs-you.ts's needAge): "now", "7m", "2h", "3d". Nothing
// here draws, so PushTests/run.sh checks it with swiftc.

import Foundation

/// How long a thing has waited since `since` (ms), short; "" when its time
/// is missing or can't be one (0, or before 2001: seconds, not ms), so a row
/// never says it waited since 1970.
func needAge(_ since: Int?, now: Date = Date()) -> String {
    guard let since, since >= 1_000_000_000_000 else { return "" }
    let m = max(0, (Int(now.timeIntervalSince1970 * 1000) - since) / 60_000)
    return m < 1 ? "now" : m < 60 ? "\(m)m" : m < 1440 ? "\(m / 60)h" : "\(m / 1440)d"
}
