# Arugula app 0.33.5

- **The app shows your Mac while Arugula's cloud is down** (#3714). When the
  desktop app was signed in and Arugula's cloud couldn't be reached, its
  window stayed blank. Now it opens this machine's own page, so you can still
  see and use your sessions here until the cloud comes back.

- **A dependency update** (#3722). The app's `cookie` library moves to 0.18.3
  for a security advisory. Nothing changes in how you use it.
