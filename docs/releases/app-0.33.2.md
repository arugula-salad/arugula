# Arugula app 0.33.2

- **A fresh install starts on today's daemon** (#3501). The app carried the
  daemon that was newest when the app was cut, so a new download opened on a
  daemon from days before, missing every fix since (on Dec 11 that was
  0.70.268, before Your work on first launch) and offering Update at once.
  This app ships with the newest daemon as of its cut. On first install, with no daemon on
  the machine yet, the app also fetches the newest daemon release, checks it
  against the release's signed sums, and on a Mac checks it's signed by the
  same team as the app before it runs. If any check fails or you're offline,
  it uses the bundled copy, with no prompt.
