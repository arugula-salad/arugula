// The Doc a New idea's agent posted (Arugula #1266): home's New ideas row
// reads "Doc ready" once its thread links one. Compiled with
// Arugula/DocRef.swift by run.sh.

import Foundation

var failedIdeaDoc = 0
func checkIdeaDoc(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedIdeaDoc += 1 }
}

func checkIdeaDocs() {
    let p = "prj_3e5d802cb4b08d43074df6c32f5344c1"
    let doc = "pdc_41103d36496873d50d0b8443f1858c87"
    let posted = "Here's the Doc: [Proof: the phone's New idea](https://app.arugula.io/p/\(p)/docs/\(doc))"
    checkIdeaDoc(DocRef.posted(in: ["Which part matters most?", "Flow proof", posted], project: p)?.doc == doc,
        "the agent's link to its Doc is found")
    checkIdeaDoc(DocRef.posted(in: [posted], project: p)?.label == "Proof: the phone's New idea", "with the link's words")
    checkIdeaDoc(DocRef.posted(in: ["Which part matters most?", "Flow proof"], project: p) == nil, "no link, no Doc")
    checkIdeaDoc(DocRef.posted(in: [], project: p) == nil, "an empty thread has none")
    checkIdeaDoc(DocRef.posted(in: ["See https://app.arugula.io/p/prj_0badf00d/docs/pdc_0123456789abcdef0123456789abcdef"], project: p) == nil,
        "another project's Doc isn't the idea's")
    let newer = "pdc_00000000000000000000000000000001"
    checkIdeaDoc(DocRef.posted(in: [posted, "Rewrote it: https://app.arugula.io/p/\(p)-my-project/docs/\(newer)", "Thanks!"], project: p)?.doc == newer,
        "the newest Doc wins, a slug after the project's id too")
}
