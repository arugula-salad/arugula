---
section: Fixed
title: iPhone builds reach TestFlight again
line: The iPhone app's builds with voice calls pass App Store Connect's checks and reach TestFlight. Calls stay voice only, and the app never turns on the camera.
headline: no
---
App Store Connect refused every build since voice calls arrived. The call SDK links the camera's APIs, so Apple requires the app to say what it would use the camera for, even though Arugula's calls never turn it on. The app now says so, and the build checks every permission its SDKs need before an upload.
