// The Acknowledgements' files as scripts/native-notices writes them
// (Arugula #2193). Compiled with Arugula/NoticesRead.swift by run.sh.

import Foundation

var failedNotices = 0
func checkNotice(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedNotices += 1 }
}

func checkNotices() {
    let file = """
        # A title
        # inputs: abc

        ## MIT License

        - anyhow\t1.0.98\thttps://github.com/dtolnay/anyhow
        - Ghostty (libghostty-vt)\t\thttps://github.com/ghostty-org/ghostty

            MIT License

            Copyright (c) 2024
        - not a package, the text's own line

        ## Apache License 2.0

        - client-sdk-swift\t2.21.0\thttps://github.com/livekit/client-sdk-swift

                                         Apache License
        """
    let n = NoticesRead.parse(file)
    checkNotice(n.count == 3, "a package a line, under its licence")
    checkNotice(n.first?.name == "anyhow" && n.first?.version == "1.0.98" && n.first?.url == "https://github.com/dtolnay/anyhow", "a package's name, version and address")
    checkNotice(n.count > 1 && n[1].name == "Ghostty (libghostty-vt)" && n[1].version == "", "a name with spaces, and no version")
    checkNotice(n.first?.text == "MIT License\n\nCopyright (c) 2024", "the text, unindented, its blank lines kept and the last ones dropped")
    checkNotice(n.count > 1 && n[0].text == n[1].text && n[1].licence == "MIT License", "packages under one licence share its text")
    checkNotice(n.last?.licence == "Apache License 2.0" && n.last?.text == "                             Apache License", "a text's own indent past the four spaces stays")
    checkNotice(NoticesRead.parse("# inputs: abc\n").isEmpty, "a file of no packages (no Package.resolved yet) has none")
    checkNotice(Set(n.map(\.id)).count == n.count, "each has its own id")
    // The app's own file (run.sh runs in PushTests).
    let core = NoticesRead.parse((try? String(contentsOfFile: "../Arugula/Notices/notices-core.txt", encoding: .utf8)) ?? "")
    checkNotice(core.contains { $0.name == "rustls" && $0.text.contains("Apache License") }, "the core's file has rustls, with its licence (Apache-2.0, as cargo-about picks it)")
    checkNotice(core.allSatisfy { !$0.text.isEmpty && !$0.licence.isEmpty }, "every crate in it has a licence and its text")
    // What LiveKit's binaries build in (#2195).
    let bundled = NoticesRead.parse((try? String(contentsOfFile: "../Arugula/Notices/notices-swift-bundled.txt", encoding: .utf8)) ?? "")
    checkNotice(bundled.contains { $0.name == "boringssl (in LiveKitWebRTC)" && !$0.text.isEmpty }, "the bundled file has WebRTC's BoringSSL, with its licence")
    checkNotice(bundled.contains { $0.name == "uniffi (in RustLiveKitFFI)" && $0.licence.contains("Mozilla") }, "the bundled file has RustLiveKitFFI's UniFFI, under the MPL")
    checkNotice(bundled.filter { $0.licence.contains("Mozilla") }.allSatisfy { $0.text.contains("https://docs.rs/crate/\($0.name.replacingOccurrences(of: " (in RustLiveKitFFI)", with: ""))/\($0.version)/source/") }, "each MPL crate's text says where its source is (MPL-2.0 §3.2)")
    checkNotice(bundled.allSatisfy { !$0.text.isEmpty && !$0.licence.isEmpty }, "everything in it has a licence and its text")
}
