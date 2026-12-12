#!/bin/bash
# Push's decrypting (Shared/WebPush.swift) against RFC 8291's example and a
# daemon's notification: main.swift's checks, with what ideadoc.swift,
# ask.swift, proposal.swift, bar.swift, invite.swift, age.swift, rooms.swift, notices.swift and guided.swift check, on a Mac (CryptoKit is
# Apple's).
# `just native-ios` runs it.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p ../build
xcrun swiftc -O ../Shared/WebPush.swift ../Arugula/ProposalRead.swift ../Arugula/AskPreviewRead.swift ../Arugula/DocRef.swift ../Arugula/Places.swift ../Arugula/TeamInviteRead.swift ../Arugula/InboxAge.swift ../Arugula/RoomsCache.swift ../Arugula/NoticesRead.swift ../Arugula/GuidedRead.swift proposal.swift ask.swift ideadoc.swift bar.swift invite.swift age.swift rooms.swift notices.swift guided.swift main.swift -o ../build/push-tests
../build/push-tests
