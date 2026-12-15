// Chat's kept rooms list (Arugula #2120): what Chat shows at once while it
// reads again, by control, account and project. Compiled with
// Arugula/RoomsCache.swift by run.sh.

import Foundation

var failedRooms = 0
func checkRoom(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedRooms += 1 }
}

func checkRoomsCache() {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rooms-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let a = Data(#"{"rooms":[{"id":"a"}]}"#.utf8)
    let b = Data(#"{"rooms":[{"id":"b"}]}"#.utf8)
    let t = Date()
    let one = RoomsCache.Key(control: "https://app.arugula.io", account: "acc_1", project: "prj_1")
    let two = RoomsCache.Key(control: "https://app.arugula.io", account: "acc_1", project: "prj_2")

    let cache = RoomsCache(folder: folder)
    checkRoom(cache.last(for: one) == nil, "nothing kept, nothing shown")
    cache.keep(a, for: one, asked: t)
    checkRoom(cache.last(for: one) == a, "the list read is kept")

    // Switching project: the last project's list is never shown for the new
    // one, which gets the skeleton until its own is read; switching back
    // shows each its own.
    checkRoom(cache.last(for: two) == nil, "another project doesn't get the last project's rooms")
    cache.keep(b, for: two, asked: t.addingTimeInterval(1))
    checkRoom(cache.last(for: two) == b && cache.last(for: one) == a, "each project shows its own")

    // Nor another account's, or another control's, for the same project.
    var other = one
    other.account = "acc_2"
    checkRoom(cache.last(for: other) == nil, "another account doesn't get them")
    other = one
    other.control = "https://dev.arugula.io"
    checkRoom(cache.last(for: other) == nil, "nor another control")
    checkRoom(one.file != two.file && !one.file.contains("/"), "each key has its own file, inside the folder")

    // Home's, the Inbox's and Chat's reads cross: a late answer to an older
    // ask doesn't replace a newer one.
    cache.keep(b, for: one, asked: t.addingTimeInterval(2))
    cache.keep(a, for: one, asked: t.addingTimeInterval(1))
    checkRoom(cache.last(for: one) == b, "an older ask's late answer doesn't replace a newer one")

    // The next launch has them, still by key.
    let launched = RoomsCache(folder: folder)
    checkRoom(launched.last(for: one) == b && launched.last(for: two) == b, "a launch reads the last one's lists")
    checkRoom(launched.last(for: other) == nil, "and only for their own key")
    let backup = try? folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup
    checkRoom(backup == true, "kept out of backups")

    // A launch before the first unlock can't read the file yet: it reads it
    // again once it can (Arugula #2213), instead of keeping none.
    let path = folder.appendingPathComponent(one.file).path
    try? FileManager.default.setAttributes([.posixPermissions: 0], ofItemAtPath: path)
    let early = RoomsCache(folder: folder)
    let locked = early.last(for: one)
    try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: path)
    checkRoom(locked == nil && early.last(for: one) == b, "a file not readable yet is read again later")

    cache.forget()
    checkRoom(cache.last(for: one) == nil && cache.last(for: two) == nil, "signing out forgets every project's")
    checkRoom(RoomsCache(folder: folder).last(for: one) == nil, "and the next launch has none")

    // Kept after a sign out, any ask counts again.
    cache.keep(a, for: one, asked: t)
    checkRoom(cache.last(for: one) == a, "after forgetting, the next read is kept")
}
