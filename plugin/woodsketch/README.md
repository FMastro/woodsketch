# WoodSketch

Design furniture and woodworking projects with Claude, in [WoodSketch](https://woodsketch.net),
a 3D modeller for people who build things out of wood.

Describe a piece and Claude builds it: boards at real stock sizes, joinery cut where parts meet,
grain direction, edge profiles. Then ask it for the things a workshop actually needs: a cut list
with a shopping list, cutting diagrams, printable build sheets, a wood-movement check that catches
a panel glued where it cannot move, or a rendered picture of the result from any angle.

The app follows along while Claude works. Open a drawing in WoodSketch, and every change Claude
makes is written back to that file and reloaded on screen as a single undo step, so you watch the
piece take shape and can take the work over by hand at any point.

## Install

```
/plugin install woodsketch --marketplace FMastro/woodsketch
```

## What you need

**[WoodSketch](https://woodsketch.net) installed**, on Windows or macOS. The plugin drives the
copy on your machine; it edits your own files and nothing leaves the computer.

## How this plugin works, exactly

**This plugin contains no server of its own.** It is four text files, and the only one that does
anything is a short launcher that Node runs.

WoodSketch's MCP server is not a separate download. It is one command of `woodsketch-cli`, the
command-line program that WoodSketch's installer puts beside the app. That program is a native
binary of about 11 MB, and a plugin may hold text files only, so it cannot be shipped in here.

So `scripts/woodsketch-mcp.js` finds that program where the installer left it and hands over to
it, giving it this process's own input and output so nothing stands between you and the server.
It looks in three places, in order, and they are all written out in the file itself:

1. `WOODSKETCH_CLI`, if you set it: a standalone copy, or a build you are working on.
2. The one path per platform that WoodSketch's own installer uses, as documented in the
   [User Guide](https://woodsketch.net/help).
3. Your `PATH`.

It downloads nothing, installs nothing, and starts nothing that WoodSketch's installer had not
already put on the machine. If it finds no copy of the program it says so and stops.

## Without the plugin

The server is a plain MCP server and can be wired up by hand instead. The
[User Guide](https://woodsketch.net/help) gives the path and the configuration for Claude Desktop,
Claude Code and anything else that speaks MCP.

## Links

- [WoodSketch](https://woodsketch.net): downloads, for Windows, macOS and Linux
- [User Guide](https://woodsketch.net/help)
- [Source and issues](https://github.com/FMastro/woodsketch)
- [Privacy](https://woodsketch.net/privacy)
