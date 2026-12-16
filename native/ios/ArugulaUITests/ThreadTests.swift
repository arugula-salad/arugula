// A message's thread opens from its room on a phone (Arugula #2270), over
// `-fixture callrows`, no control needed: an ordinary message's "3 replies ›"
// and a call's item's both open their thread, with its Reply box.

import XCTest

final class ThreadTests: XCTestCase {
    private func launch() -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-fixture", "callrows"]
        app.launch()
        return app
    }

    private func opens(_ app: XCUIApplication, _ link: String, title: String) {
        let replies = app.buttons[link].firstMatch
        XCTAssertTrue(replies.waitForExistence(timeout: 10), "\(link) isn't in the room")
        replies.tap()
        XCTAssertTrue(app.navigationBars[title].waitForExistence(timeout: 5), "\(link) didn't open its thread")
        let reply = app.textFields["chat-draft"].exists ? app.textFields["chat-draft"] : app.textViews["chat-draft"]
        XCTAssertTrue(reply.waitForExistence(timeout: 5), "the thread has no reply box")
        XCTAssertEqual(reply.placeholderValue, "Reply")
        app.navigationBars.buttons.firstMatch.tap()
        XCTAssertTrue(replies.waitForExistence(timeout: 5))
    }

    func testAnOrdinaryMessagesRepliesOpenItsThread() {
        let app = launch()
        XCTAssertTrue(app.buttons["message-replies-4"].waitForExistence(timeout: 10))
        XCTAssertTrue(app.buttons["message-replies-4"].label.hasPrefix("3 replies"), app.buttons["message-replies-4"].label)
        opens(app, "message-replies-4", title: "Thread")
    }

    func testACallItemsRepliesOpenItsThread() {
        opens(launch(), "call-item-replies", title: "Call")
    }

    func testAMessageWithNoRepliesHasNoLink() {
        let app = launch()
        XCTAssertTrue(app.buttons["message-replies-4"].waitForExistence(timeout: 10))
        XCTAssertFalse(app.buttons["message-replies-2"].exists)
    }
}
