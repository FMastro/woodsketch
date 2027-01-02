# Designing with an AI assistant

WoodSketch ships a command-line program beside the app, `woodsketch-cli`, and one of the things
it can be is an **MCP server** — the way an AI assistant such as Claude talks to a program on
your own computer. Connected, the assistant can build a piece from a description, read a drawing
you made by hand, change it a part at a time, and write the cut list, the cut sheet, the build
sheets and the movement check.

**The app follows along while it works.** Have the assistant save the drawing early. WoodSketch
watches the file it has open and reads it again whenever it changes, keeping your camera, your
selection and your undo history — so you leave the drawing open, ask for a change, and watch it
land. WoodSketch itself sends nothing anywhere — the assistant runs the program on your own
machine, against your own files. What you ask for and what the tools answer still travel to
whoever makes the assistant, the way the rest of that conversation does.

## Where the program is

It is installed with the app, so there is nothing else to download:

| | |
|---|---|
| **Windows** | `%LOCALAPPDATA%\WoodSketch\current\woodsketch-cli.exe` |
| **macOS** | `/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli` |
| **Linux** (`.deb`, `.rpm`) | `/usr/bin/woodsketch-cli` |

On Windows, `current` is the folder the app keeps itself in and repoints when it updates, so a
path through it keeps working after an update.

Installed from the Linux **AppImage**, or want the command line without the app at all? Every
release carries a standalone zip per platform — `woodsketch-cli-<version>-<platform>.zip` on the
[releases page](https://github.com/FMastro/woodsketch/releases) — holding that one program. Put
it anywhere you like and use that path below.

## The quick way: in one click

Two of these do the whole thing for you, and neither needs a path typed anywhere.

**Claude Desktop.** Every release carries an **MCP bundle** per platform —
`WoodSketch-win-x64.mcpb` and the rest, on the
[releases page](https://github.com/FMastro/woodsketch/releases). Download the one for your
machine and open it: Claude Desktop installs the server and configures it, the way a browser
installs an extension. The bundle carries its own copy of `woodsketch-cli`, built alongside the
app it shipped with, so the two can never be different versions.

**Claude Code.** One line:

```
/plugin install woodsketch --marketplace FMastro/woodsketch
```

That plugin holds no server of its own. It is a short launcher that finds the copy of
`woodsketch-cli` that WoodSketch's installer already put on your machine — the paths in the table
above — and hands over to it. So WoodSketch has to be installed, and nothing else is downloaded.

Either way you can skip the rest of this page. What follows is how to do it by hand, which is
worth knowing if you use another client, keep the program somewhere of your own, or want to see
exactly what is being configured.

## Claude Desktop

Claude Desktop reads a file called `claude_desktop_config.json`:

| | |
|---|---|
| **Windows** | `%APPDATA%\Claude\claude_desktop_config.json` |
| **Windows** (Microsoft Store build) | `%LOCALAPPDATA%\Claude-Data\<a long id>\claude_desktop_config.json` |
| **macOS** | `~/Library/Application Support/Claude/claude_desktop_config.json` |

The Store build of Claude for Windows is sandboxed, so its settings are redirected into
`Claude-Data` and there is no `Claude` folder under `%APPDATA%` at all. If you can't find the
file where you expect it, that is why — look in the other place before creating a new one, or
Claude will read the one you didn't write.

Add a `woodsketch` entry under `mcpServers`, with your own path to the program:

```json
{
  "mcpServers": {
    "woodsketch": {
      "command": "C:\\Users\\YOUR-NAME\\AppData\\Local\\WoodSketch\\current\\woodsketch-cli.exe",
      "args": ["mcp"]
    }
  }
}
```

`%LOCALAPPDATA%` is no use here: this file is read by a program rather than by a shell, so
nothing expands it and the path has to be written out in full. To get yours, paste
`%LOCALAPPDATA%\WoodSketch\current` into File Explorer's address bar and copy the path it lands
on, or run `echo %LOCALAPPDATA%` at a Command Prompt. A path with `YOUR-NAME` still in it starts
nothing, and the only thing Claude Desktop says about it is that WoodSketch stopped running.

The file usually has settings in it already, and `mcpServers` goes **beside** them, inside the
outermost braces — not inside anything else, and not in place of what is there:

```json
{
  "coworkUserFilesPath": "...",
  "preferences": { ... },
  "mcpServers": {
    "woodsketch": { "command": "...", "args": ["mcp"] }
  }
}
```

Mind the commas — one after the entry before it, none after the last — and double the
backslashes in a Windows path, as above, since a single one starts an escape. If Claude starts
with no servers at all rather than saying anything is wrong, a file that no longer parses is the
first thing to suspect.

Then quit Claude Desktop completely — the tray icon as well as the window — and start it again.
WoodSketch appears in its list of local MCP servers.

## Claude Code

One command, with your own path:

```
claude mcp add woodsketch -- "C:\Users\YOUR-NAME\AppData\Local\WoodSketch\current\woodsketch-cli.exe" mcp
```

## Any other MCP client

There is nothing WoodSketch-specific to configure. It is a local program speaking MCP over its
standard input and output: the command is the path to `woodsketch-cli` and the one argument is
`mcp`.

## Checking it works

Ask the assistant what WoodSketch tools it has. It should list twenty-one, among them `build`,
`open`, `save`, `cut_list`, `movement` and `render`.

If nothing appears, run `woodsketch-cli mcp` yourself in a terminal. It should sit there quietly,
waiting — that is a server waiting to be spoken to, and it means the path is right and the
program runs. Press `Ctrl+C` to stop it. If instead you get an error, or "not found", the path in
the configuration is the thing to fix.

## Working together

A few things worth knowing, whoever the assistant is:

- **Ask it to save early**, to a `.woodsketch` file you then open in the app. Every later change
  is written to that same file, which is what lets you watch the piece being built.
- **It works in real stock.** Ask for a nightstand in cherry and you get boards cut from cherry
  of a thickness cherry is sold in, with real joints cut into them — not a box that says cherry.
- **Tell it what your yard sells.** Materials start out in US sizes. Say "plywood here comes in 6,
  12 and 18 mm, in 2440 × 1220 sheets" and it sets those for the cut list to pick from. Sizes you
  set yourself in the Materials panel stay as you left them when it edits the drawing.
- **It can read what you drew.** Point it at a drawing you made by hand (or a SketchUp `.skp`)
  and it reads it back as a recipe, so "make this one 4 inches wider" is a thing you can say
  about your own work.
- **Some drawings it will only read.** Before it edits, it rebuilds the drawing from what it
  read and measures the result against what you gave it. If something wouldn't survive the trip
  it says what, and edits that drawing in the app rather than through the assistant. Imported
  models are where this happens: paint laid on one face at a time has nowhere to go in a recipe,
  where a part is one material all through.
- **Say what matters and let it choose the rest.** Overall size, the wood, and how the carcase
  goes together are worth being specific about; it will pick stock thicknesses and joint sizes
  that suit if you don't.

What the assistant itself reads is
[docs/AGENTS.md](https://github.com/FMastro/woodsketch/blob/main/docs/AGENTS.md) — the recipe
format, the coordinates, every tool and what it takes. It is also served as the `guide` tool, so
a connected assistant has already read it.
