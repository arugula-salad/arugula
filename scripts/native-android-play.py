#!/usr/bin/env python3
"""Uploads an AAB to a Play track, for scripts/native-android-release (#1250),
through the Play Developer API (androidpublisher v3): an edit, the bundle, the
track's release, and the edit committed. The service account's JSON key comes
on stdin.
    native-android-play.py PACKAGE TRACK AAB VERSION_CODE"""

import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

import jwt

package, track, aab, code = sys.argv[1:5]
account = json.load(sys.stdin)
API = "https://androidpublisher.googleapis.com"
app = f"/androidpublisher/v3/applications/{package}"


def token():
    now = int(time.time())
    claims = {
        "iss": account["client_email"],
        "scope": "https://www.googleapis.com/auth/androidpublisher",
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


class Refused(Exception):
    pass


def call(method, path, body=None, data=None, kind="application/json"):
    if body is not None:
        data = json.dumps(body).encode()
    req = urllib.request.Request(API + path, data, method=method)
    req.add_header("Authorization", "Bearer " + bearer)
    if data is not None:
        req.add_header("Content-Type", kind)
    try:
        with urllib.request.urlopen(req, timeout=600) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        raise Refused(f"{method} {path}: {e.code} {e.read().decode(errors='replace')}") from None


try:
    edit = call("POST", f"{app}/edits", {})["id"]
except Refused as e:
    if " 404 " in str(e) or "not found" in str(e).lower():
        sys.exit(
            f"Play has no app {package} that this service account can release.\n"
            "  Create its app record, upload the first AAB by hand in the Play Console,\n"
            "  and grant the service account release access (native/android/README.md#play)."
        )
    sys.exit(str(e))


def must(*args, **kw):
    try:
        return call(*args, **kw)
    except Refused as e:
        sys.exit(str(e))


with open(aab, "rb") as f:
    bundle = must(
        "POST",
        f"/upload{app}/edits/{edit}/bundles?uploadType=media",
        data=f.read(),
        kind="application/octet-stream",
    )
print(f"uploaded versionCode {bundle['versionCode']} ({bundle['sha256']})", flush=True)


def release(status):
    return {"track": track, "releases": [{"versionCodes": [code], "status": status}]}


# An app that has never been rolled out is a draft app: Play takes only draft
# releases for it until its first release is rolled out in the Console.
status = "completed"
try:
    call("PUT", f"{app}/edits/{edit}/tracks/{track}", release(status))
except Refused as e:
    if "draft app" not in str(e).lower():
        sys.exit(str(e))
    status = "draft"
    must("PUT", f"{app}/edits/{edit}/tracks/{track}", release(status))
must("POST", f"{app}/edits/{edit}:commit")
if status == "draft":
    print(
        f"versionCode {code} is a draft release on {track}: the app is still a draft in Play,\n"
        "  so roll this release out once in the Play Console (Testing > Internal testing)."
    )
else:
    print(f"versionCode {code} is out to {track} testers")
