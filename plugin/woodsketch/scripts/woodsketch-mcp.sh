#!/bin/sh
# Starts the MCP server that comes with WoodSketch and relays its stdin and stdout.
#
# This plugin carries no server of its own. WoodSketch is a 3D modeller -- a native program of
# about 40 MB -- and its MCP server is one command of the program's own command-line tool,
# installed with it. A plugin holds text files only, so what this script does is find that
# program where the installer put it and hand over to it. Nothing is downloaded, nothing is
# installed, and nothing runs that WoodSketch's own installer did not already put on the machine.
#
# Everything this script looks at is written out below. In order: an explicit WOODSKETCH_CLI, the
# one path per platform that WoodSketch's installer uses, then the PATH.
#
# Every message goes to stderr, never stdout: stdout carries JSON-RPC and a stray line of text
# on it would break the protocol.

set -eu

# Hand over to a program, if it is there and runnable. Written as an `if` with no `else` so that
# a path which isn't there leaves this returning 0 and the search carries on.
hand_over_to() {
    if [ -n "${1:-}" ] && [ -x "$1" ]; then
        exec "$1" mcp
    fi
}

# 1. Told outright: a standalone copy, or a build somebody is working on.
hand_over_to "${WOODSKETCH_CLI:-}"

# 2. Where WoodSketch's own installer puts it. These paths are the ones the User Guide documents
#    at <https://woodsketch.net/help>, under "Working with an assistant".
case "$(uname -s 2>/dev/null || echo windows)" in
    Darwin)
        hand_over_to "/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli"
        ;;
    Linux)
        hand_over_to "/usr/bin/woodsketch-cli"
        ;;
    *)
        # Windows, by way of the shell Claude Code brings with it. LOCALAPPDATA is a Windows path
        # with backslashes in it, which this shell wants as forward slashes. `current` is the
        # folder the app keeps itself in and repoints when it updates, so this path survives one.
        if [ -n "${LOCALAPPDATA:-}" ]; then
            hand_over_to "$(printf '%s' "$LOCALAPPDATA" | tr '\' '/')/WoodSketch/current/woodsketch-cli.exe"
        fi
        ;;
esac

# 3. On the PATH: installed from a Linux package, or a standalone zip put somewhere sensible.
if on_the_path=$(command -v woodsketch-cli 2>/dev/null); then
    hand_over_to "$on_the_path"
fi

echo "WoodSketch's command-line program (woodsketch-cli) was not found." >&2
echo "Install WoodSketch from https://woodsketch.net, or set WOODSKETCH_CLI to the path of the program." >&2
exit 1
