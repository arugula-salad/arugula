// The third-party notices the app carries (Arugula #2193), read from the
// files scripts/native-notices writes into Arugula/Notices: the Rust core's
// crates, the Swift packages, what LiveKit's WebRTC and RustLiveKitFFI
// binaries build in (#2195) and the fonts. Nothing here draws, so
// PushTests/run.sh checks it with swiftc; Notices.swift shows them.

import Foundation

/// One package the app links or bundles, and its licence's text.
struct Notice: Identifiable, Hashable {
    let id: Int
    let name: String
    let version: String
    let url: String
    let licence: String
    let text: String
}

enum NoticesRead {
    /// The files, as the bundle has them (Xcode copies Arugula/Notices' to its top).
    static let files = ["notices-core", "notices-swift", "notices-swift-bundled", "notices-fonts"]

    /// Every file's notices, by name.
    static func load(_ bundle: Bundle = .main) -> [Notice] {
        var all: [Notice] = []
        for file in files {
            guard let url = bundle.url(forResource: file, withExtension: "txt"),
                let text = try? String(contentsOf: url, encoding: .utf8)
            else { continue }
            all += parse(text, from: all.count)
        }
        return all.sorted { ($0.name.lowercased(), $0.version) < ($1.name.lowercased(), $1.version) }
    }

    /// A file's notices: `## licence`, its packages (`- name\tversion\turl`)
    /// and the text they share, each line indented four spaces.
    static func parse(_ file: String, from first: Int = 0) -> [Notice] {
        var out: [Notice] = []
        var licence: String?
        var packages: [[String]] = []
        var text: [String] = []
        func flush() {
            guard let licence else { return }
            while text.last == "" { text.removeLast() }
            let body = text.joined(separator: "\n")
            for p in packages {
                out.append(Notice(id: first + out.count, name: p[0], version: p.count > 1 ? p[1] : "", url: p.count > 2 ? p[2] : "", licence: licence, text: body))
            }
        }
        for line in file.split(separator: "\n", omittingEmptySubsequences: false) {
            if line.hasPrefix("## ") {
                flush()
                licence = String(line.dropFirst(3))
                packages = []
                text = []
            } else if licence == nil {
                continue
            } else if line.hasPrefix("- ") && text.isEmpty {
                packages.append(line.dropFirst(2).split(separator: "\t", omittingEmptySubsequences: false).map(String.init))
            } else if line.hasPrefix("    ") {
                text.append(String(line.dropFirst(4)))
            } else if line.isEmpty && !text.isEmpty {
                text.append("")
            }
        }
        flush()
        return out
    }
}
