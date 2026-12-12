// Acknowledgements (Arugula #2193), from the account's menu: every crate,
// Swift package and font the app links or bundles, a row each, and its
// licence's text a tap away. NoticesRead.swift reads the files.

import SwiftUI

struct NoticesScreen: View {
    let close: () -> Void
    @State private var notices: [Notice] = []

    var body: some View {
        NavigationStack {
            List(notices) { n in
                NavigationLink(value: n) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(n.version.isEmpty ? n.name : "\(n.name) \(n.version)").font(Face.mono(14)).foregroundStyle(Palette.fg)
                        Text(n.licence).font(Face.ui(12)).foregroundStyle(Palette.dim)
                    }
                }
                .listRowBackground(Palette.surface)
            }
            .scrollContentBackground(.hidden)
            .background(Palette.void)
            .accessibilityIdentifier("notices")
            .navigationTitle("Acknowledgements")
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: Notice.self) { NoticeText(notice: $0) }
            .task { if notices.isEmpty { notices = NoticesRead.load() } }
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { Button("Close", action: close).accessibilityIdentifier("notices-close") }
            }
        }
    }
}

/// One package's licence, whole.
private struct NoticeText: View {
    let notice: Notice

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if let url = URL(string: notice.url), !notice.url.isEmpty {
                    Link(notice.url, destination: url).font(Face.mono(12))
                }
                Text(notice.text).font(Face.mono(11)).foregroundStyle(Palette.fg).textSelection(.enabled)
            }
            .padding()
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(Palette.void)
        .navigationTitle(notice.name)
        .navigationBarTitleDisplayMode(.inline)
    }
}
