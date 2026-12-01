# Your machines, your team

This page moved to **[docs.arugula.io/teams](https://docs.arugula.io/teams/)**;
signing in and joining machines are on [control](https://docs.arugula.io/control/),
and sharing a session on [sharing](https://docs.arugula.io/sharing/). Chat
and threads are on for a team when its owners turn them on (*Chat* under
*Teams* on control's page, native #203): [labs.md](labs.md#threads-and-chat).

A machine is in one place: *Just me*, or one team. The host menu and
*Machines…* say which on each machine's line, with what it
means (who sees its panes, who counts as its owner); so does *Join to* when
you add a machine. To work with more than one team, keep the machine
*Just me* and share a session with each team (*Share*, beside the
session's name; on a phone, *Share session…* in the sheet, or *Share* on a
pane's card in the swarm and on its notification, #237). Putting it in a team gives that team every pane that isn't
private, makes the team's owners its owners too, and takes it from any team
it was in (#778).

## Making a team

A team is made on your machines page (control's page), not in the app at
app.arugula.io: the app's avatar menu, at the bottom left, has *Your
settings*, *Project settings*, *Team settings*, *Status*, *Send feedback…*
and *Sign out*, and no *Teams…*. *Team settings* edits a team that exists.

1. Open your machines page: the app's chat-off notice links to it
   (*Teams on your machines page*), or go to control's address with `#teams`
   on the end.
2. Open the account menu (your avatar: at the bottom left of a machine's
   page, or in the top bar with no machine open) and choose *Teams…*.
3. Type the team's name and choose *Make a team*. A team of one is fine:
   you're its owner.
4. In the app, open *Team settings*, then *Chat*, and turn chat on.

There is no `arugula` command that makes a team yet. The CLI can make a
project in a team that exists (`arugula project new NAME --team TEAM`), but
changing a team's members is for the browser.

## Moving a personal project into a team

In the app, open the project's *Project settings* and choose *Move to
project…*: pick what to move (linked repos, boards, issues, Docs) and the
team's project it goes to, or a new project the team owns. From a terminal,
`arugula project split --name NAME --owner TEAM` plans the move into a new
team project, and `--yes` does it. `--into PROJECT` moves into one that
exists (see [cli.md](cli.md#projects-and-linked-repos)). The plan says what
comes along and how each issue is renumbered before anything moves.

## A chief of staff needs a team

A chief of staff's staff room is a chat room, and chat is a team's. In a
personal project, starting one fails with "a staff room is in a team's
project". Make a team (a team of one is enough), turn its chat on, move the
project into it, then start the chief of staff again. See
[chief-of-staff.md](chief-of-staff.md).
