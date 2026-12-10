import Foundation

/// The last rooms list control gave (`GET /api/chat`, Arugula #2120), as it
/// came: Chat shows it at once and reads again behind it, instead of a
/// spinner until control answers. Home, the Inbox and Chat each read the list,
/// and each keeps what it got here. It's kept in memory and in the app's
/// caches, so a launch has it too; signing out forgets it.
final class RoomsCache: @unchecked Sendable {
    static let shared = RoomsCache(file: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?.appendingPathComponent("chat-rooms.json"))

    private let file: URL?
    private let lock = NSLock()
    private var bytes: Data?
    /// When the list kept was asked for: an answer to an older ask, come in
    /// late, doesn't replace a newer one.
    private var asked: Date?
    private var read = false

    init(file: URL?) { self.file = file }

    /// Keep what an ask made at `asked` was answered.
    func keep(_ data: Data, asked: Date) {
        lock.lock()
        defer { lock.unlock() }
        if let last = self.asked, asked < last { return }
        self.asked = asked
        bytes = data
        read = true
        if let file { try? data.write(to: file, options: [.atomic, .completeFileProtection]) }
    }

    /// The last list kept, from memory, else from the last launch's.
    func last() -> Data? {
        lock.lock()
        defer { lock.unlock() }
        if !read {
            read = true
            bytes = file.flatMap { try? Data(contentsOf: $0) }
        }
        return bytes
    }

    func forget() {
        lock.lock()
        defer { lock.unlock() }
        bytes = nil
        asked = nil
        read = true
        if let file { try? FileManager.default.removeItem(at: file) }
    }
}
