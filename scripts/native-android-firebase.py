#!/usr/bin/env python3
"""Uploads an APK to Firebase App Distribution, for
scripts/native-android-release --firebase (#1250), through its API
(firebaseappdistribution v1): the APK uploaded to the app, the upload's
operation polled for its release, the release's notes set, and the release
distributed to tester groups. The service account's JSON key comes on stdin,
the release notes in the file NOTES.
    native-android-firebase.py APP_ID APK NOTES GROUPS"""

import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

import jwt

app_id, apk, notes_file, groups = sys.argv[1:5]
account = json.load(sys.stdin)
API = "https://firebaseappdistribution.googleapis.com"
# An app id is 1:PROJECT_NUMBER:android:HASH.
app = f"projects/{app_id.split(':')[1]}/apps/{app_id}"


def token():
    now = int(time.time())
    claims = {
        "iss": account["client_email"],
        "scope": "https://www.googleapis.com/auth/cloud-platform",
        "aud": account["token_uri"],
        "iat": now,
        "exp": now + 3600,
    }
    assertion = jwt.encode(claims, account["private_key"], algorithm="RS256")
    body = urllib.parse.urlencode(
        {"grant_type": "urn:ietf:params:oauth:grant-type:jwt-bearer", "assertion": assertion}
    ).encode()
    with urllib.request.urlopen(urllib.request.Request(account["token_uri"], body)) as r:
        return json.load(r)["access_token"]


bearer = token()


def call(method, path, body=None, data=None, headers=None):
    if body is not None:
        data = json.dumps(body).encode()
    req = urllib.request.Request(API + path, data, method=method)
    req.add_header("Authorization", "Bearer " + bearer)
    if body is not None:
        req.add_header("Content-Type", "application/json")
    for k, v in (headers or {}).items():
        req.add_header(k, v)
    try:
        with urllib.request.urlopen(req, timeout=600) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        text = e.read().decode(errors="replace")
        if e.code in (403, 404) and "upload" in path:
            sys.exit(
                f"App Distribution refused the upload ({e.code}): {text}\n"
                f"  Has App Distribution been started for {app_id} (Firebase console >\n"
                "  App Distribution > Get started), and does the service account have\n"
                "  the Firebase App Distribution Admin role? (native/android/README.md#firebase)"
            )
        sys.exit(f"{method} {path}: {e.code} {text}")


with open(apk, "rb") as f:
    op = call(
        "POST",
        f"/upload/v1/{app}/releases:upload",
        data=f.read(),
        headers={
            "Content-Type": "application/octet-stream",
            "X-Goog-Upload-Protocol": "raw",
            "X-Goog-Upload-File-Name": os.path.basename(apk),
        },
    )

# The upload is processed in the background: its operation says when.
deadline = time.time() + 600
while not op.get("done"):
    if time.time() > deadline:
        sys.exit(f"App Distribution is still processing the upload ({op['name']})")
    time.sleep(3)
    op = call("GET", f"/v1/{op['name']}")
if "error" in op:
    sys.exit(f"App Distribution couldn't take the APK: {op['error']}")
result = op["response"]
release = result["release"]
name = release["name"]
print(
    f"uploaded {release.get('displayVersion')} ({release.get('buildVersion')}): "
    f"{result.get('result', '').lower().replace('_', ' ')}",
    flush=True,
)

with open(notes_file) as f:
    notes = f.read()[:16000]
call("PATCH", f"/v1/{name}?updateMask=release_notes.text", {"releaseNotes": {"text": notes}})

aliases = [g.strip() for g in groups.split(",") if g.strip()]
call("POST", f"/v1/{name}:distribute", {"groupAliases": aliases})
print(f"distributed to {', '.join(aliases)}: {release.get('firebaseConsoleUri', name)}")
