#!/usr/bin/env python3
"""Build the MCP bundle (`.mcpb`) that installs WoodSketch's server into Claude Desktop.

A bundle is a folder with a `manifest.json` and the program it runs, which `mcpb pack` zips.
That saves somebody finding `claude_desktop_config.json` and hand-editing JSON with doubled
backslashes in it, which is where everyone setting this up has got stuck, the author included.

One bundle per platform, because `platform_overrides` in the MCPB manifest keys on `win32` and
`darwin` and not on architecture, so a single bundle cannot choose between x64 and arm64. The
release workflow runs this once per Windows and macOS channel, next to the CLI zips it already
builds, and the bundle carries the copy of `woodsketch-cli` built in that same job -- so a
bundle can never hold a different version from the app it shipped beside.

**The tools are read out of the server, not written down here.** The script starts the very
binary it is about to pack, asks it over MCP what tools it has, and writes that into the
manifest. A list typed into this file would be wrong the first time a tool was renamed and
nobody would notice; read from the server it is right by construction.

Usage:
    python -I scripts/make-mcpb.py --version 0.2.11 --cli path/to/woodsketch-cli \\
        --platform win32 --out build/mcpb
Then:
    mcpb validate build/mcpb/manifest.json && mcpb pack build/mcpb WoodSketch-win-x64.mcpb
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

# The manifest spec version this is written against.
MANIFEST_VERSION = "0.3"

# Claude Desktop runs on these two, so these are the bundles worth building.
PLATFORMS = ("win32", "darwin")

DESCRIPTION = "Design furniture and woodworking projects in WoodSketch: build a piece from a recipe, cut joinery, read a cut list, check wood movement, and render it."

LONG_DESCRIPTION = """\
WoodSketch is a 3D modeller for people who build things out of wood. This connects Claude to the \
copy on your own machine.

Describe a piece and Claude builds it: boards at real stock sizes, joinery cut where parts meet, \
grain direction, edge profiles. Then ask for what a workshop actually needs -- a cut list with a \
shopping list, cutting diagrams, printable build sheets, a wood-movement check that catches a \
panel glued where it cannot move -- or a rendered picture from any angle.

The app follows along while Claude works. Open a drawing in WoodSketch and every change is \
written back to that file and reloaded on screen as one undo step, so you watch the piece take \
shape and can take the work over by hand at any point.

Everything happens on your computer: the server reads and writes your own files and reaches no \
network.\
"""


def tools_from(cli):
    """Ask the server what tools it has, over the protocol a client would use."""
    hello = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "make-mcpb", "version": "1"}},
    }
    ask = {"jsonrpc": "2.0", "id": 2, "method": "tools/list"}
    said = json.dumps(hello) + "\n" + json.dumps(ask) + "\n"
    done = subprocess.run([cli, "mcp"], input=said, capture_output=True, text=True, timeout=120)
    if done.returncode != 0:
        sys.exit("the server exited %d: %s" % (done.returncode, done.stderr.strip()[:400]))
    answers = [json.loads(line) for line in done.stdout.splitlines() if line.strip()]
    for answer in answers:
        if answer.get("id") == 2:
            # Name and description only. A bundle's tool list is for a person reading the
            # listing; the schemas are the server's to hand over when a client connects.
            return [{"name": t["name"], "description": t["description"]} for t in answer["result"]["tools"]]
    sys.exit("the server never answered tools/list")


def manifest(version, platform, program, tools):
    entry = "server/" + program
    return {
        "manifest_version": MANIFEST_VERSION,
        "name": "woodsketch",
        "display_name": "WoodSketch",
        "version": version,
        "description": DESCRIPTION,
        "long_description": LONG_DESCRIPTION,
        "author": {"name": "Fred Mastropasqua", "url": "https://woodsketch.net"},
        "repository": {"type": "git", "url": "https://github.com/FMastro/woodsketch.git"},
        "homepage": "https://woodsketch.net",
        "documentation": "https://woodsketch.net/help",
        "support": "https://github.com/FMastro/woodsketch/issues",
        "icon": "icon.png",
        "license": "MIT OR Apache-2.0",
        "keywords": ["woodworking", "furniture", "cad", "cut-list", "joinery"],
        "server": {
            "type": "binary",
            "entry_point": entry,
            # `${__dirname}` is the installed bundle's own folder, which is the only way the
            # program can be named: nobody knows where Claude Desktop will unpack it.
            "mcp_config": {"command": "${__dirname}/" + entry, "args": ["mcp"]},
        },
        "tools": tools,
        "compatibility": {"platforms": [platform]},
    }


def check(built, folder):
    """Refuse to write a bundle that couldn't install, rather than packing it and finding out."""
    for field in ("manifest_version", "name", "version", "description", "author", "server"):
        if not built.get(field):
            sys.exit("the manifest has no %s, which is required" % field)
    entry = os.path.join(folder, built["server"]["entry_point"])
    if not os.path.isfile(entry):
        sys.exit("the manifest's entry_point names %s, which isn't there" % built["server"]["entry_point"])
    if not built["tools"]:
        sys.exit("no tools were read out of the server")
    icon = os.path.join(folder, built["icon"])
    if not os.path.isfile(icon):
        sys.exit("the manifest names an icon at %s, which isn't there" % built["icon"])


def main():
    parse = argparse.ArgumentParser(description="Build an MCP bundle folder for one platform.")
    parse.add_argument("--version", required=True, help="the app version this bundle ships with")
    parse.add_argument("--cli", required=True, help="the woodsketch-cli built in this job")
    parse.add_argument("--platform", required=True, choices=PLATFORMS)
    parse.add_argument("--out", required=True, help="the folder to build (made, and emptied first)")
    parse.add_argument("--icon", default="assets/icon/woodsketch-1024.png")
    args = parse.parse_args()

    if not os.path.isfile(args.cli):
        sys.exit("no such program: %s" % args.cli)

    program = os.path.basename(args.cli)
    folder = args.out
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(os.path.join(folder, "server"))

    packed = os.path.join(folder, "server", program)
    shutil.copy2(args.cli, packed)
    os.chmod(packed, 0o755)
    shutil.copy2(args.icon, os.path.join(folder, "icon.png"))

    # Read the tools out of the copy in the bundle, so what is described is what will run.
    tools = tools_from(packed)
    built = manifest(args.version, args.platform, program, tools)
    check(built, folder)

    with open(os.path.join(folder, "manifest.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(built, f, indent=2)
        f.write("\n")

    size = sum(os.path.getsize(os.path.join(root, f)) for root, _, fs in os.walk(folder) for f in fs)
    print("built %s for %s: %d tools, %.1f MiB" % (folder, args.platform, len(tools), size / 1048576))


if __name__ == "__main__":
    main()
