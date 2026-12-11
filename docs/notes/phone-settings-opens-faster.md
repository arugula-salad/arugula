---
section: Fixed
title: Phone apps: Settings opens faster, without a spinner
line: On an iPhone, iPad or Android phone, Settings is signed in and loading while More is open, and opens again at once, with the shape of its list instead of a spinner.
headline: no
---
Settings in the iPhone, iPad and Android apps is the web's page in a web view. Each open used to make a new web view, sign it in again and download the whole page with nothing cached, behind a spinner. Now the app keeps one web view for as long as it's open. It starts and signs in while More is open (on Android, while your picture's menu is open too), before you tap. Later opens go straight to the page, from the web view's cache. Until the page has drawn, Settings shows the shape of its list. Running, from More, opens in the same web view. Signing out of the app ends the web view's sign-in, as before.
