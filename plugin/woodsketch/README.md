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

**[WoodSketch](https://woodsketch.net) installed**, on Windows, macOS or Linux. The plugin drives
the copy on your machine; it edits your own files and nothing leaves the computer.

## What is in this plugin

**One skill, and nothing else.** `skills/woodsketch/SKILL.md` is a page of instructions that
teaches Claude how to design in WoodSketch: where the program is, how a project recipe is
written, which commands to run, and what to be careful of. It is text. It carries no program of
its own, installs nothing, and downloads nothing.

The work is done by `woodsketch-cli`, the command-line program that WoodSketch's installer puts
beside the app. Claude runs it the way it runs any other command, so you see and approve each
one. The skill tells Claude to look in three places, in this order:

1. `WOODSKETCH_CLI`, if you set it: a standalone copy, or a build you are working on.
2. The one path per platform that WoodSketch's own installer uses, as documented in the
   [User Guide](https://woodsketch.net/help).
3. Your `PATH`.

If it finds no copy, the skill says so and stops rather than trying to install anything.

## Driving it over MCP instead

`woodsketch-cli` also has an MCP server built in, which hands an assistant the same work as
twenty tools rather than as shell commands, and keeps track of which drawing is open. This plugin
does not configure it, but it is one command, and the
[User Guide](https://woodsketch.net/help) gives the configuration for Claude Desktop, Claude Code
and anything else that speaks MCP:

```
woodsketch-cli mcp
```

Every [release](https://github.com/FMastro/woodsketch/releases) also carries a packaged bundle
(`.mcpb`) that installs that server into Claude Desktop in one click.

## Links

- [WoodSketch](https://woodsketch.net): downloads, for Windows, macOS and Linux
- [User Guide](https://woodsketch.net/help)
- [Source and issues](https://github.com/FMastro/woodsketch)
- [Privacy](https://woodsketch.net/privacy)
