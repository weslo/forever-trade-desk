#!/usr/bin/env bash
# Fails if the release build holds something that must never ship: the port that lets test tools drive the
# app, which has no password, or the user folder of whoever built it.
#
#   cargo build --features test-port
#   cargo build --release
#   bash tools/checks/check-release.sh
#
# It looks for text that only those two have. The development build has to hold both, or finding nothing in
# the release build would prove nothing.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

app=forever-trade-desk
home=$HOME
if [ "${OS:-}" = Windows_NT ]; then
    app=$app.exe
    home=$(cygpath -w "$HOME")
fi

for build in debug release; do
    if [ ! -f "target/$build/$app" ]; then
        echo "There's no $build build to check. The top of this script says how to make both." >&2
        exit 1
    fi
done

holds() { LC_ALL=C grep -qaF -- "$2" "target/$1/$app"; }

check() { # what it is, and the text only that has
    if ! holds debug "$2"; then
        echo "The development build doesn't hold $1, so this check proves nothing." >&2
        exit 1
    fi
    if holds release "$2"; then
        echo "The release build holds $1. Don't ship it." >&2
        exit 1
    fi
}

check "the test port" egui_inspection
check "a user folder" "$home"
echo "The release build holds no test port and no user folder."
