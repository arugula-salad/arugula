// An Inbox card's age (Arugula #2119), as the web's needAge says it.
// Compiled with Arugula/InboxAge.swift by run.sh.

import Foundation

var failedAge = 0
func checkAge(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedAge += 1 }
}

func checkAges() {
    let now = Date(timeIntervalSince1970: 1_796_935_638.540)
    let ms = 1_796_935_638_540
    let min = 60_000
    checkAge(needAge(ms, now: now) == "now", "just now is now")
    checkAge(needAge(ms - 59_999, now: now) == "now", "under a minute is now")
    checkAge(needAge(ms + 5_000, now: now) == "now", "a clock a little ahead is now, not a negative age")
    checkAge(needAge(ms - 7 * min, now: now) == "7m", "minutes are m")
    checkAge(needAge(ms - 59 * min, now: now) == "59m", "up to an hour")
    checkAge(needAge(ms - 60 * min, now: now) == "1h", "an hour is 1h")
    checkAge(needAge(ms - (2 * 60 + 59) * min, now: now) == "2h", "hours round down")
    checkAge(needAge(ms - 1440 * min, now: now) == "1d", "a day is 1d")
    checkAge(needAge(ms - 3 * 1440 * min - 5 * 60 * min, now: now) == "3d", "days round down")
    checkAge(needAge(nil, now: now) == "", "no time says nothing")
    checkAge(needAge(0, now: now) == "", "0 says nothing, never since 1970")
    checkAge(needAge(1_796_935_638, now: now) == "", "seconds, not ms, say nothing")
}
