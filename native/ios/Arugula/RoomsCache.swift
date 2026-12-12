import Foundation

/// The last rooms list control gave (`GET /api/chat`, Arugula #2120), as it
/// came: Chat shows it at once and reads again behind it, instead of a
/// spinner until control answers. Home, the Inbox and Chat each read the list,
/// and each keeps what it got here. It's kept by control, account and project
/// (`Key`): a list read for one is never shown for another, which gets the
/// skeleton until its own is read. It's kept in memory and in the app's
/// caches, out of backups, so a launch has it too; signing out forgets it.
final class RoomsCache: @unchecked Sendable {
    /// Whose list: the control it came from, the account signed in, and the
    /// project open when it was asked for.
    struct Key: Hashable {
        var control: String
        var account: String
        var project: String

        /// Its file's name: the key's bytes in hex, so no id can reach
        /// outside the folder.
        var file: String { Data("\(control)\n\(account)\n\(project)".utf8).map { String(format: "%02x", $0) }.joined() + ".json" }
    }

    static let shared = RoomsCache(folder: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?.appendingPathComponent("chat-rooms", isDirectory: true))

    private let folder: URL?
    private let lock = NSLock()
    private var bytes: [Key: Data] = [:]
    /// When each list kept was asked for: an answer to an older ask, come in
    /// late, doesn't replace a newer one.
    private var asked: [Key: Date] = [:]
    /// The keys whose file was read, or which have none to read.
    private var read: Set<Key> = []

    init(folder: URL?) { self.folder = folder }

    /// Keep what an ask for `key` made at `asked` was answered.
    func keep(_ data: Data, for key: Key, asked: Date) {
        lock.lock()
        defer { lock.unlock() }
        if let last = self.asked[key], asked < last { return }
        self.asked[key] = asked
        bytes[key] = data
        read.insert(key)
        guard var folder else { return }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // Caches aren't backed up; this says so in so many words.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        // Readable from the first unlock after a restart, as the app's own
        // files are by default: a launch with the phone locked (a push, a
        // call) still reads and keeps it. Complete protection refused both
        // while locked (Arugula #2213).
        try? data.write(to: folder.appendingPathComponent(key.file), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }

    /// The last list kept for `key`, from memory, else from the last
    /// launch's; never another key's.
    func last(for key: Key) -> Data? {
        lock.lock()
        defer { lock.unlock() }
        if !read.contains(key) {
            // A file there but not readable yet (before the first unlock) is
            // read again next time, not taken for none.
            do {
                bytes[key] = try folder.map { try Data(contentsOf: $0.appendingPathComponent(key.file)) }
                read.insert(key)
            } catch CocoaError.fileReadNoSuchFile {
                read.insert(key)
            } catch {}
        }
        return bytes[key]
    }

    /// Every account's and project's, at sign out.
    func forget() {
        lock.lock()
        defer { lock.unlock() }
        bytes = [:]
        asked = [:]
        read = []
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }
}
