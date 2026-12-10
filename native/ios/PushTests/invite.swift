// Invites to a team in Needs you (Arugula #2100): `GET /api/teams`' `invited`
// read, the web's words and expiry, and where Join and Decline go. Compiled
// with Arugula/TeamInviteRead.swift by run.sh.

import Foundation

var failedInvite = 0
func checkInvite(_ ok: Bool, _ what: String) {
    print(ok ? "ok   \(what)" : "FAIL \(what)")
    if !ok { failedInvite += 1 }
}

func checkInvites() async throws {
    let teams = Data("""
    {"teams": [{"team": "tm_1", "name": "Mine"}], "asked": [],
     "invited": [
       {"id": "tpi_1", "team": "tm_2", "name": "Acme", "role": "editor", "by_name": "Sam", "expires": 1700604800000, "new": true},
       {"id": "tpi_2", "team": "tm_3", "name": "Labs", "role": "viewer", "by_name": "", "expires": 1700000000000},
       {"id": "tpi_3", "name": "No team"}
     ]}
    """.utf8)
    let read = try TeamInvite.read(teams)
    checkInvite(read.map(\.id) == ["tpi_1", "tpi_2"], "invited is read, and one it can't read is left out")
    checkInvite(try TeamInvite.read(Data(#"{"teams": []}"#.utf8)).isEmpty, "no invited, no invites")

    let acme = read[0], labs = read[1]
    checkInvite(acme.title == "Join Acme", "its title is the web's: Join Acme")
    checkInvite(acme.line == "Sam invited you to Acme as an editor.", "its line names who and the role")
    checkInvite(labs.line == "An owner invited you to Labs as a viewer.", "no name: An owner")

    let now = 1_700_000_000_000.0
    checkInvite(acme.expiresIn(now: now) == "expires in 7 days", "a week left: expires in 7 days")
    checkInvite(labs.expiresIn(now: now) == "expires in 1 min", "lapsing: expires in 1 min")
    var soon = labs
    soon.expires = now + 5 * 3_600_000
    checkInvite(soon.expiresIn(now: now) == "expires in 5 h", "hours: expires in 5 h")

    checkInvite(TeamInvite.path("tpi_1", join: true) == "/api/me/team-invites/tpi_1/accept", "Join accepts")
    checkInvite(TeamInvite.path("tpi_1", join: false) == "/api/me/team-invites/tpi_1/decline", "Decline declines")
    checkInvite(TeamInvite.path("a/b", join: true) == "/api/me/team-invites/a%2Fb/accept", "its id is escaped")

    var posted: [String] = []
    let joined = try await acme.answer(join: true) { posted.append($0) }
    let declined = try await labs.answer(join: false) { posted.append($0) }
    checkInvite(posted == ["/api/me/team-invites/tpi_1/accept", "/api/me/team-invites/tpi_2/decline"], "Join and Decline post to control")
    checkInvite(joined == "Joined Acme" && declined == "Declined", "and say what was done")
    struct Refused: Error {}
    let failed = await (try? labs.answer(join: true) { _ in throw Refused() }) == nil
    checkInvite(failed, "a refusal is thrown, for the row to show")
}
