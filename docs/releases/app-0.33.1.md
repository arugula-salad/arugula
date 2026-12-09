# Arugula app 0.33.1

- **Calls use your microphone** (#3414). A call in a thread could only
  listen in the app: the app refused the microphone to the page the call
  runs on. Now a call can use it. When macOS has the microphone off for
  Arugula, the call bar says so and its **Open Microphone Settings** button
  opens the right pane of System Settings; turn it on, then Unmute.

- **Undo, Redo and Cut on the Mac** (#3413). The Edit menu now has Undo,
  Redo and Cut, so ⌘Z, ⇧⌘Z and ⌘X work in every text field: chat's
  composer, a thread's reply, the edit box and the rest. Before, only Copy,
  Paste and Select All did.

- **A call button and call bar in a thread** (#3364). 📞 in a room's head
  starts the thread's call or joins the one that's on. The bar shows who's
  in it and who's talking, with Mute and Leave, and "Transcribed" when what
  people say is written into the thread. Away from the room, it shrinks to a
  dock at the bottom right that leads back.

- **"Just this machine" is remembered** (#2821). Choose it on the sign-in
  page and the app opens on this machine's page at the next launch, not on
  sign-in. Signing in, or the machine moving to another control, clears it.

- **The display face is back** (#3080). The Arugula wordmark on the sign-in
  page and the no-machines header is set in Big Shoulders Display again.

- **Your own app isn't held by remote input off** (#3287). With remote input
  off, your own Mac's app was treated as a viewer and told it couldn't answer
  for your session. It now reaches its own machine directly, still
  end-to-end sealed, so it answers as before.

- **Joining in plainer words** (#2652). The sign-in page and a dropped
  machine say to add the machine in Arugula cloud, with no talk of approving
  devices.

- **The window keeps to its own pages** (#2686). Only the app's own pages
  and the daemon's stay in the window, and only the daemon's own port gets
  the window's permissions. Downloads, such as recovery codes and a Doc's
  Markdown, still work.

- **The macOS camera prompt** (#2664) says the camera is for scanning a QR
  code.

It carries the newest arugulad release.

```no-notes
#2458
#2987
#3303
```
