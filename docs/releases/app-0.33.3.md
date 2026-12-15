# Arugula app 0.33.3

- **Signing in from the app lands back in the app** (#3502). Signing in from
  the desktop app's top bar added the machine to your account, then left the
  app on its own "Sign the app in" page for a second trip to the browser,
  with the browser stuck on app.arugula.io and nothing saying to go back.
  Now, once the machine is in, the app's sign-in carries on by itself: choose
  **Allow** in the browser, and it ends on a **You're in** page that brings
  the Arugula app to the front, with an **Open Arugula** button in case your
  browser asks first.

- **A fresh install gets the newest signed daemon.** This app ships with the
  newest daemon as of its cut. And since daemon releases are now signed and
  notarized on the Mac, 0.33.2's first-install check (#3501) can verify the
  newest release's daemon and use it, so new downloads no longer start a
  release behind.
