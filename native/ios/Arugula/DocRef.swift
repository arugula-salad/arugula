// A Doc's link in a message's text, and the Doc a New idea's agent posted
// (Arugula #1266): no UI, so PushTests/ideadoc.swift runs it on a Mac.
// DocViews.swift opens what these find.

import Foundation

/// A project Doc, as a link to its page names it.
struct DocRef: Hashable, Identifiable {
    let project: String
    let doc: String
    /// What the link said, when it said more than its address.
    var label: String?
    var id: String { doc }
    static func == (a: DocRef, b: DocRef) -> Bool { a.doc == b.doc }
    func hash(into h: inout Hasher) { h.combine(doc) }

    // `/p/prj_…/docs/pdc_…`, on any host, a slug after either id.
    private static let path = #/\/p\/(prj_[0-9a-f]+)(?:-[^\/\s)#?]*)?\/docs\/(pdc_[0-9a-f]+)/#
    private static let labelled = #/\[([^\]\n]+)\]\((\S+?)\)/#

    /// Every Doc a message's text links to, each once, in order. A Markdown
    /// link's text is its label, unless it's a comment's own `On “…”`.
    static func all(in text: String) -> [DocRef] {
        var labels: [String: String] = [:]
        for m in text.matches(of: labelled) {
            if let p = String(m.2).firstMatch(of: path), !m.1.hasPrefix("On “") { labels[String(p.2)] = String(m.1) }
        }
        var seen = Set<String>()
        return text.matches(of: path).compactMap { m in
            let doc = String(m.2)
            guard seen.insert(doc).inserted else { return nil }
            return DocRef(project: String(m.1), doc: doc, label: labels[doc])
        }
    }
}

extension DocRef {
    /// The Doc a New idea's agent posted in its thread: the newest link to a
    /// Doc of the idea's project, in the messages' texts oldest first.
    static func posted(in texts: [String], project: String) -> DocRef? {
        for text in texts.reversed() {
            if let d = all(in: text).last(where: { $0.project == project }) { return d }
        }
        return nil
    }
}
