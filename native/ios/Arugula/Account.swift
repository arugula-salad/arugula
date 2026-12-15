// The account, in every place's heading (Arugula #1361), now that You has
// left the tab bar: your picture opens your name, Settings, Send feedback,
// the app's version, Acknowledgements (Notices.swift) and Sign out, as the
// web's avatar menu; the bell beside it opens the Inbox (Inbox.swift).
// Settings is the web's page, in a web view here: control hands the app's
// sign-in to it (`POST /api/handoff`, Arugula #1420) for a web session of
// its own, which signing out ends (one web view for the app's run, Arugula
// #2121). Send feedback goes to control's `POST /api/feedback` as the
// person signed in. Your picture is control's (`/api/chat/avatar/{account}`),
// as the web shows it.

import SwiftUI
import WebKit

/// Your picture (your initials in your tone until it comes, as chat shows
/// people), opening the account's menu.
struct AccountMenu: View {
    @EnvironmentObject private var scope: Scope
    @EnvironmentObject private var app: AppModel
    @State private var feedback = false
    @State private var settings = false
    @State private var notices = false
    @State private var picture: UIImage?

    var body: some View {
        Menu {
            Section {
                Button {} label: {
                    Text(scope.me?.name ?? "Signed in")
                    if let login = scope.me?.login { Text(login) }
                }
                .disabled(true)
            }
            Section {
                Button { settings = true } label: { Label("Settings", systemImage: "gearshape") }
                    .accessibilityIdentifier("account-settings")
                Button { feedback = true } label: { Label("Send feedback", systemImage: "exclamationmark.bubble") }
                    .accessibilityIdentifier("account-feedback")
            }
            Section {
                Text(verbatim: "Arugula \(Self.version)")
                Button { notices = true } label: { Label("Acknowledgements", systemImage: "doc.text") }
                    .accessibilityIdentifier("account-notices")
                Button("Sign out", role: .destructive) { app.signOut() }
                    .accessibilityIdentifier("sign-out")
            }
        } label: {
            Avatar(name: scope.me?.name ?? scope.me?.login ?? "?", size: 36, picture: picture)
                .clipShape(Circle())
        }
        .accessibilityLabel("You: \(scope.me?.name ?? "your account")")
        .accessibilityIdentifier("account")
        .sheet(isPresented: $feedback) {
            if let control = app.control { FeedbackSheet(control: control) { feedback = false } }
        }
        .fullScreenCover(isPresented: $settings) {
            if let control = app.control { SettingsScreen(control: control) { settings = false } }
        }
        .sheet(isPresented: $notices) { NoticesScreen { notices = false } }
        .task(id: scope.me?.account) {
            guard let account = scope.me?.account, let control = app.control else { return }
            picture = (try? await control.bytes("/api/chat/avatar/\(account)")).flatMap(UIImage.init(data:))
        }
    }

    /// The app's version and build, as Settings › General › About says it.
    static var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String
        return build.map { "\(short) (\($0))" } ?? short
    }
}

/// The platform page's address, which `/control.json` names: where the
/// web's Settings and anything else the app can't open itself live.
enum Platform {
    static func origin(_ control: Control?) async -> URL? {
        guard let base = control?.url.flatMap({ URL(string: $0) }) else { return nil }
        struct Info: Decodable { var platform: String? }
        guard let (data, _) = try? await URLSession.shared.data(from: base.appending(path: "control.json")),
            let p = (try? JSONDecoder().decode(Info.self, from: data))?.platform
        else { return nil }
        return URL(string: p)
    }
}

/// Send feedback, as the web's sheet: what it is, a title and what happened.
struct FeedbackSheet: View {
    let control: Control
    let close: () -> Void
    @State private var kind = "bug"
    @State private var title = ""
    @State private var words = ""
    @State private var contact = true
    @State private var busy = false
    @State private var problem: String?
    @State private var sent: String?

    private static let kinds: [(String, String)] = [
        ("bug", "Something's broken"), ("missing", "Something's missing"), ("idea", "An idea"), ("praise", "Praise"), ("other", "Other"),
    ]

    var body: some View {
        NavigationStack {
            Form {
                Picker("What is it", selection: $kind) {
                    ForEach(Self.kinds, id: \.0) { Text($0.1).tag($0.0) }
                }
                TextField("Title", text: $title).accessibilityIdentifier("feedback-title")
                TextField("What happened", text: $words, axis: .vertical)
                    .lineLimit(4...12)
                    .accessibilityIdentifier("feedback-body")
                Toggle("You may contact me about it", isOn: $contact)
                if let sent {
                    Text("Sent as \(sent). Thank you.").foregroundStyle(Palette.ok)
                } else if let problem {
                    Text(problem).font(Face.mono(12)).foregroundStyle(Palette.danger)
                }
            }
            .scrollContentBackground(.hidden)
            .background(Palette.void)
            .navigationTitle("Send feedback")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(sent == nil ? "Cancel" : "Done", action: close) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") { Task { await send() } }
                        .disabled(busy || sent != nil || title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        .accessibilityIdentifier("feedback-send")
                }
            }
        }
    }

    private func send() async {
        busy = true
        defer { busy = false }
        let body: [String: Any] = [
            "kind": kind, "title": String(title.prefix(200)), "body": words, "contact_ok": contact,
            "source": "person", "surface": "other",
            "context": ["version": AccountMenu.version, "os": "other"],
        ]
        do {
            let got = try await control.call("POST", "/api/feedback", body: body)
            let shown = (try? JSONSerialization.jsonObject(with: got) as? [String: Any])?["shown"] as? String
            sent = shown.flatMap { $0.isEmpty ? nil : $0 } ?? "feedback"
            problem = nil
        } catch {
            problem = describe(error)
        }
    }
}

/// Settings, the web's page, in a web view (Arugula #1420): the app asks
/// control for a one-time code with its session, and the web view posts it,
/// in the request's body, for a web session of its own and the page. Pages
/// off control's and the platform's hosts open in the browser. An iPhone's
/// More opens the web's Running in it too (Arugula #1928). The web view is
/// the app's one (WebPane), warm and signed in from More, and a skeleton
/// shaped like Settings stands in until the page is drawn (Arugula #2121).
struct SettingsScreen: View {
    let control: Control
    var page = WebPage.settings
    let close: () -> Void
    @ObservedObject private var pane = WebPane.shared
    @Environment(\.horizontalSizeClass) private var width

    var body: some View {
        NavigationStack {
            ZStack {
                WebPaneView(view: pane.view).accessibilityIdentifier("settings-web")
                if let problem = pane.problem {
                    Problem(message: problem)
                } else if !pane.painted {
                    SettingsSkeleton().transition(.opacity)
                }
            }
            .animation(.easeOut(duration: 0.15), value: pane.painted)
            .background(Palette.void)
            .navigationTitle(page.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: width == .regular ? .topBarTrailing : .topBarLeading) {
                    Button("Close", action: close).accessibilityIdentifier("settings-close")
                }
            }
        }
        .onAppear { pane.open(control, page: page) }
        .onDisappear { pane.leave() }
    }
}

/// The web's pages' one web view (Arugula #2121): made and signed in when
/// More opens, before a tap, and kept for the app's run, so opening Settings
/// again is a move within a signed-in page whose app shell is in the HTTP
/// cache. Its store is in memory, the app run's: nothing of it reaches the
/// disk. It hands over again only when its web session is gone. Signing
/// out, or another sign-in, ends that web session at control, as signing
/// out there would.
@MainActor
final class WebPane: NSObject, ObservableObject, WKNavigationDelegate, WKUIDelegate {
    static let shared = WebPane()

    @Published private(set) var view: WKWebView?
    /// The page a screen wants is drawn (`webPainted`), or waiting longer
    /// would show nothing more.
    @Published private(set) var painted = false
    @Published private(set) var problem: String?
    private var store = WKWebsiteDataStore.nonPersistent()
    private lazy var keep = WebKeep<Control> { [unowned self] in self.reset() }
    private var control: Control? { keep.owner }
    private var base: URL?
    /// Control's host, where the web session's cookie is.
    private var controlHost = ""
    /// Where the page may go in here: control's host and the platform's.
    private var hosts: Set<String> = []
    private var platform: URL?
    private var sign = WebSign.out
    private var handing: Task<Void, Never>?
    /// The page a screen shows, while one does.
    private var want: String?
    /// A load `go` started hasn't committed: the page there is the last one.
    private var moving = false
    private var watching: Task<Void, Never>?
    private var watchId = 0
    /// This open has handed over again once already.
    private var again = false

    /// Make the web view and sign it in, for `page`, unless it is already.
    func warm(_ control: Control, page: WebPage = .settings) {
        keep.use(control)
        if view == nil { view = make() }
        if sign == .out {
            sign = .handing
            let to = want ?? page.path
            handing = Task { await handOver(to: to) }
        }
        if watching == nil { watch() }
    }

    /// A screen shows `page`.
    func open(_ control: Control, page: WebPage) {
        want = page.path
        problem = nil
        painted = false
        again = false
        warm(control, page: page)
        go()
        watch()
    }

    /// The screen has closed: the view stays, signed in, for the next.
    func leave() {
        want = nil
    }

    /// Signed out, or signed in as another: the web session ends at control,
    /// and the view and its store go.
    func end() { keep.end() }

    private func reset() {
        handing?.cancel()
        handing = nil
        watching?.cancel()
        watching = nil
        if let view {
            view.stopLoading()
            view.removeFromSuperview()
            Self.signOut(store, host: controlHost, stored: SessionStore.load())
        }
        view = nil
        store = .nonPersistent()
        base = nil
        platform = nil
        hosts = []
        controlHost = ""
        sign = .out
        moving = false
        want = nil
        painted = false
        problem = nil
    }

    private func make() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = store
        let view = WKWebView(frame: .zero, configuration: config)
        view.navigationDelegate = self
        view.uiDelegate = self
        view.isOpaque = false
        view.backgroundColor = UIColor(Palette.void)
        view.scrollView.backgroundColor = UIColor(Palette.void)
        view.translatesAutoresizingMaskIntoConstraints = false
        #if DEBUG
            view.isInspectable = true
        #endif
        return view
    }

    /// `POST /api/handoff` with the app's session, then the web view posts
    /// the code, in the request's body, to `/auth/handoff`.
    private func handOver(to path: String) async {
        defer { if !Task.isCancelled { handing = nil } }
        guard let control,
            let base = control.url.flatMap({ URL(string: $0.trimmingCharacters(in: CharacterSet(charactersIn: "/"))) }),
            let host = base.host()
        else {
            sign = .out
            return fail("This app isn't signed in.")
        }
        async let origin = Platform.origin(control)
        do {
            let got = try await control.call("POST", "/api/handoff", body: [:])
            guard let code = (try? JSONSerialization.jsonObject(with: got) as? [String: Any])?["code"] as? String else {
                sign = .out
                return fail("Control didn't hand the sign-in over.")
            }
            let platform = await origin
            guard !Task.isCancelled, control === self.control, let view else { return }
            self.base = base
            self.platform = platform
            controlHost = host
            hosts = Set([host, platform?.host()].compactMap { $0 })
            var request = URLRequest(url: base.appending(path: "auth/handoff"))
            request.httpMethod = "POST"
            request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
            request.httpBody = Data(handoffBody(code: code, to: want ?? path).utf8)
            sign = .landing
            view.load(request)
        } catch {
            if Task.isCancelled { return }
            sign = .out
            fail(describe(error))
        }
    }

    /// Signed in: the page wanted, unless it's the one there. Never while
    /// the hand-over is landing: a load then would cut the platform page's
    /// sign-in hop short.
    private func go() {
        guard sign == .signedIn, let view, let want, let base, let url = webPageURL(want, platform: platform, control: base) else { return }
        if view.url?.host() != url.host() || view.url?.path() != want {
            moving = true
            view.load(URLRequest(url: url))
        }
    }

    /// Ask the page whether it's drawn (`webPainted`): the first time after
    /// the hand-over, it's signed in (its hop is done); while a screen
    /// waits, its page is there. A screen waits 20 s at most, then sees
    /// whatever the web view shows; a hand-over nobody waits on, a minute.
    private func watch() {
        watching?.cancel()
        watchId += 1
        let id = watchId
        watching = Task {
            let started = Date.now
            while !Task.isCancelled, view != nil, sign != .out, sign != .signedIn || (want != nil && !painted) {
                let waited = Date.now.timeIntervalSince(started)
                if sign == .landing || sign == .signedIn, !moving, let view,
                    (try? await view.evaluateJavaScript("document.querySelector('\(webPainted)') !== null")) as? Bool == true
                {
                    if sign == .landing {
                        sign = .signedIn
                        go()
                    }
                    if sign == .signedIn, !moving, want != nil { painted = true }
                } else if want != nil, waited > 20 {
                    painted = true
                } else if want == nil, waited > 60 {
                    break
                }
                try? await Task.sleep(for: .milliseconds(120))
            }
            if id == watchId { watching = nil }
        }
    }

    private func fail(_ message: String) {
        problem = message
    }

    /// The web session ends at control, as signing out there would: its
    /// cookie, from the web view's store, in the app's stored sign-in.
    private static func signOut(_ store: WKWebsiteDataStore, host: String, stored: String?) {
        guard !host.isEmpty, let stored else { return }
        store.httpCookieStore.getAllCookies { cookies in
            guard var v = try? JSONSerialization.jsonObject(with: Data(stored.utf8)) as? [String: Any],
                let mine = v["cookie"] as? String, let name = mine.split(separator: "=").first.map(String.init),
                let web = cookies.first(where: { $0.name == name && ($0.domain == host || $0.domain == ".\(host)") }),
                "\(name)=\(web.value)" != mine
            else { return }
            v["cookie"] = "\(name)=\(web.value)"
            guard let data = try? JSONSerialization.data(withJSONObject: v),
                let c = try? Control(stored: String(decoding: data, as: UTF8.self))
            else { return }
            Task.detached { await c.signOut() }
        }
    }

    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let to = action.request.url else { return .cancel }
        if !(action.targetFrame?.isMainFrame ?? true) { return .allow }
        switch webNav(to, control: controlHost, hosts: hosts) {
        case .stay:
            return .allow
        case .browser:
            UIApplication.shared.open(to, options: [:], completionHandler: nil)
            return .cancel
        case .handOverAgain:
            // A fresh view, as the first time: this one's page has just
            // tried its hop, and wouldn't try again for a while.
            if again {
                sign = .out
                fail("Settings couldn't sign in. Close it and open it again.")
            } else if let control {
                let wanted = want
                end()
                want = wanted
                again = true
                warm(control)
            }
            return .cancel
        }
    }

    func webView(_ view: WKWebView, didCommit _: WKNavigation!) { moving = false }

    func webView(_ view: WKWebView, didFail _: WKNavigation!, withError e: Error) { failed(e) }
    func webView(_ view: WKWebView, didFailProvisionalNavigation _: WKNavigation!, withError e: Error) { failed(e) }

    private func failed(_ e: Error) {
        if (e as NSError).code == NSURLErrorCancelled { return }
        moving = false
        // The hand-over didn't land: the next open hands over again.
        if sign == .landing { sign = .out }
        fail(e.localizedDescription)
    }

    /// `window.open`: the browser.
    func webView(_ view: WKWebView, createWebViewWith _: WKWebViewConfiguration, for action: WKNavigationAction,
        windowFeatures _: WKWindowFeatures) -> WKWebView?
    {
        if let u = action.request.url { UIApplication.shared.open(u) }
        return nil
    }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) { view.reload() }
}

/// WebPane's web view, in whichever screen shows it.
struct WebPaneView: UIViewRepresentable {
    let view: WKWebView?

    func makeUIView(context: Context) -> UIView {
        let box = UIView()
        box.backgroundColor = UIColor(Palette.void)
        return box
    }

    func updateUIView(_ box: UIView, context: Context) {
        guard let view, view.superview !== box else { return }
        view.removeFromSuperview()
        box.addSubview(view)
        NSLayoutConstraint.activate([
            view.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            view.topAnchor.constraint(equalTo: box.topAnchor),
            view.bottomAnchor.constraint(equalTo: box.bottomAnchor),
        ])
    }
}

/// What stands in for the web's Settings until it's drawn (Arugula #2121):
/// its scopes' tabs and its rows, in the app's colors, breathing.
struct SettingsSkeleton: View {
    private static let rows: [(CGFloat, CGFloat)] = [(120, 170), (150, 120), (96, 190), (132, 140), (110, 160), (140, 110), (100, 150)]
    @State private var faint = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                ForEach(0..<3, id: \.self) { _ in bar(64, 28, radius: 14) }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)
            ForEach(Self.rows.indices, id: \.self) { i in
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 7) {
                        bar(Self.rows[i].0, 14)
                        bar(Self.rows[i].1, 10)
                    }
                    Spacer()
                    bar(8, 14, radius: 2)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
                Rectangle().fill(Palette.raised).frame(height: 0.5).padding(.leading, 16)
            }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Palette.void)
        .opacity(faint ? 0.55 : 1)
        .animation(.easeInOut(duration: 0.9).repeatForever(autoreverses: true), value: faint)
        .onAppear { faint = true }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading")
        .accessibilityIdentifier("settings-skeleton")
    }

    private func bar(_ width: CGFloat, _ height: CGFloat, radius: CGFloat = 4) -> some View {
        RoundedRectangle(cornerRadius: radius).fill(Palette.raised).frame(width: width, height: height)
    }
}
