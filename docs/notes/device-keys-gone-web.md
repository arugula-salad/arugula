---
section: Removed
title: Browsers and the desktop app keep no device keys
line: Every page reaches your machines with Arugula cloud's tokens, and the screens that approved or checked a device key are gone.
---
A browser or the desktop app's window from before kept a device key, which it used for what Arugula cloud didn't sign yet. Nothing uses one now: the page deletes the keys it kept, makes none, and reaches every machine with a machine token, as a browser signed in for the first time already did. What changes on the page:

- **Machines:** a cloud workspace has no Allow or Stop. Arugula adds cloud workspaces to the projects that use them. A machine's row has no Details (its fingerprint and who approved it), and "Someone verifying you?" is gone.
- **Sharing a session:** it goes on Arugula cloud's word for who someone is. There's no Verify, no "new key" warning and no check that someone's key changed since you first shared.
- **Adding a machine:** every machine's join is the one-click Add; there's no Approve and no fingerprint to compare. A join link from an older Arugula CLI (`arugula login --device`) says to run `arugula login --browser` there, and one from an older phone app says to update the app.
- **Teams:** no notice that a member's key changed or that a version was signed by a device removed since. Changes go on Arugula cloud's word, and changing the owners still takes your passkey.
- **A passkey reset:** cancel one that's waiting from Sign-in and account with a passkey; the Machines panel's "This wasn't me: cancel" went with the device key that signed it.
