# Arugula app 0.33.4

- **The signed-in app types into its own Mac** (#3684). After you signed the
  desktop app in, it reached its own machine the way a remote viewer does, so
  you could watch your sessions but not type into them or answer their
  prompts. Now the app talks to the machine it runs on directly: type, answer
  and move sessions there as you would in a terminal.

- **The first run says what it's setting up** (#3686). The "Setting up
  Arugula" screen now says what it installs and why, and waits for you to
  choose **Next** instead of moving on by itself.

- **Guided sessions record the screen from the app** (#3580). When a guided
  session runs on this Mac, the desktop app records its screen itself until
  the session ends, with no separate recorder to start.

- **No device keys** (#3617, #3630). The app keeps no device keys any more:
  it reaches your machines with tokens, as the web client does, and push
  subscriptions and read-only links no longer go through device certificates.
  Nothing changes in how you use it.
