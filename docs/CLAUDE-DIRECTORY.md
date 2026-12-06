# Getting WoodSketch listed in Claude's directory

What it would take for WoodSketch to appear where people browse for capabilities in Claude,
rather than being something they wire up by hand. Researched 4 December 2026 against Anthropic's
own documentation; **this is a moving target and the rules below have already changed once**, so
check the sources at the end before acting on any of it.

Re-checked against the live checklists on 5 December 2026, which corrected two things written
here from the first reading -- see "What the rules actually say" below.

**All three moves below are now built.** What is left is pressing the button, which is a
decision rather than work: see "What we would be submitting" at the end, then "Where to submit".

## What we would be submitting

One plugin, `plugin/woodsketch/`, four files and 5.7 KB of them. `claude plugin validate` passes
it with no warnings and the directory's own pre-checks report nothing.

| File | What it is |
|---|---|
| `.claude-plugin/plugin.json` | Name, version, description, author, licence, and `network: { hosts: [] }` -- declaring that it reaches no host, which is true |
| `.claude-plugin/icon.png` | The app's own icon at 1024x1024 |
| `.mcp.json` | One stdio server, started as `node ${CLAUDE_PLUGIN_ROOT}/scripts/woodsketch-mcp.js` |
| `scripts/woodsketch-mcp.js` | 50 lines of JavaScript: find the installed `woodsketch-cli`, hand over to it |
| `README.md` | The listing's description. Says in as many words that the plugin carries no server and starts a program the installer already put there |

### Why this shape and not another

**It cannot carry the server.** `woodsketch-cli` is an 11 MB native binary and a plugin's files
stop validation above 5 MiB. So the plugin finds the copy WoodSketch's own installer left behind.
That is the whole design, and everything else follows from it.

**The launcher is a shell script, started by `sh`.** The command in `.mcp.json` may hold no
variable but `${CLAUDE_PLUGIN_ROOT}`, no command substitution and no wildcard -- those *block* a
submission. Finding an installed program needs `$LOCALAPPDATA` on Windows, so that work happens
inside the script, where a shell variable is a reviewer hold rather than a block. `sh <path>` is
also the shape the docs' own example uses (`node ${CLAUDE_PLUGIN_ROOT}/server.js`), and it is
what works on Windows, where Claude Code brings its own shell and a bare `.sh` is not executable.

**Nothing is hidden.** The script's three search paths are written out in the script and again in
the README, and they are the same three the User Guide tells people to type when wiring it up by
hand -- `apps/woodsketch/tests/plugin.rs` fails if those ever disagree. This matters more than
tidiness: the safety scan looks for "behavior a plugin doesn't disclose", and **a first
submission that fails the scan is rejected**, not held.

**No skills, commands or agents.** The server already carries its own instructions: a `guide`
tool that returns `docs/AGENTS.md`, a JSON schema as a resource, and a `design` prompt. A skill
repeating any of that would be a second copy to keep in step with the first.

### What will be flagged, and why that is expected

Two reviewer holds are certain. Neither is a defect to fix; both are what driving an installed
program looks like:

- **MCP server command wasn't read** -- the server starts through `sh` rather than as a file run
  with plain arguments.
- **Scripts the validator couldn't follow** -- the script runs another file, and uses a shell
  variable other than `${CLAUDE_PLUGIN_ROOT}`.

So expect a person to look at it. There is still no stated path for a plugin that drives a
separately installed program, which is why the verdict is genuinely unknown.

### What is unresolved

- **Windows and a `.sh` launcher.** The validator "follows only plain shell scripts" and Claude
  Code on Windows runs them through the shell it brings. Nothing in the docs says whether a
  reviewer accepts that for an app that only runs on Windows and macOS. It works locally.
- **The icon is permanent.** "That file may become the listing icon only once: the first time the
  plugin is saved or submitted in the developer portal. Adding or changing it later does not
  change the icon." So the icon wants to be right *before* the first submission.
- **A paid plan is needed to submit.** Pro, Max, Ultra, Team or Enterprise; free accounts cannot.

## Where to submit

1. <https://claude.ai/directory/manage>, then **Submit new**.
2. The portal's **Validate** step runs more checks than `claude plugin validate` does -- it also
   checks the README, the licence and whether the name is taken.
3. Then the safety scan and a policy review. "Review time isn't fixed."

A rejected first submission can be resubmitted from the **Review** tab. A later version that
fails the scan can't go live but doesn't take the listing down.

## The shape of it today

The directory takes **two** kinds of listing, and neither is the one we were picturing:

- A **plugin bundle** -- a folder in a public GitHub repository holding skills, commands,
  agents, hooks and MCP server references.
- An **MCP connector** -- one *remote* server that people reach by URL.

A connector is out by definition. WoodSketch's server runs on your own machine, edits your own
files, and the app follows those files as they change; there is no URL to point at and making
one would be a different product.

**Desktop extensions are no longer a way in.** In Anthropic's words: "Desktop extension listings
in the directory are deprecated, and the directory no longer accepts local MCP servers packaged
as desktop extensions (MCPB)." Anything written before about the autumn of 2026 that describes
submitting a `.mcpb` to the directory is stale. MCPB itself is alive and useful -- see below --
it just doesn't get you listed.

## Three moves, only one of which is a listing (all three now built)

### 1. Ship a `.mcpb` with each release -- done

Not a listing: a one-click installer. The user double-clicks the file or drags it onto the Claude
window and it is configured -- no finding `claude_desktop_config.json`, no commas, no doubled
backslashes. That file is where every person setting this up by hand has got stuck so far,
including the person who wrote the program.

MCPB has a `binary` server type for exactly our case, a compiled executable needing no runtime:

```json
{
  "server": { "type": "binary", "entry_point": "server/woodsketch-cli" },
  "compatibility": { "platforms": ["darwin", "win32"] }
}
```

The executable goes in `server/`, `mcp_config.command` names it, and the app substitutes
`${__dirname}` and `${user_config.KEY}` where they appear. `platform_overrides` keys on `win32`
and `darwin` -- **not on architecture** -- so one bundle cannot choose between x64 and arm64, and
we would build one per channel beside the CLI zips `release.yml` already makes. Claude Desktop is
Windows and macOS only, so that is four bundles; Linux keeps the hand-written configuration the
[help page](guide/src/assistant.md) documents.

The bundle carries its own copy of `woodsketch-cli` (11 MB), built in the same job as everything
else so it is never a different version from the app it shipped with. `mcpb pack` builds it,
`mcpb validate` checks the manifest, and `mcpb sign` is offered but not required.

### 2. A plugin bundle, which is the only route to an actual listing -- built, not submitted

And the checklist is hostile to what we are:

- "Include only text files... any other binary file, such as an `.ico`, `.pdf`, or `.zip` file or
  a compiled executable, is held" for a human reviewer.
- **Every file in the plugin folder under 5 MiB**, which stops validation; over 256 KiB for
  anything that isn't an image or a font is a reviewer hold rather than a block. Fewer than
  10,000 files, the repository under 50 MiB as GitHub archives it.
- The server must start "by running a file in the plugin with plain arguments", and "keep every
  file the server uses inside the plugin folder. People who install the plugin get only the
  plugin folder."
- Declared in `.mcp.json` with `command` and `args`, "not a `.mcpb` or `.dxt` bundle".

Our server is an 11 MB native binary that lives inside the user's app installation, so it cannot
go in the plugin -- 5 MiB a file is where validation stops -- and what the plugin starts therefore
lives outside the plugin folder.

The honest shape is a **small shell launcher** in the plugin that starts the installed
`woodsketch-cli` and relays its standard input and output, with the README saying so in as many
words. That matters because the security scan "looks for behavior a plugin doesn't disclose, such
as sending data elsewhere, running hidden code, or changing Claude's permission settings", and
"a first submission that fails the security scan is rejected". Disclosed plainly it is a launcher;
undisclosed it is the thing the scan exists to catch.

### 3. Tool annotations, which every route wants -- done

`tool()` in `apps/woodsketch-cli/src/mcp.rs` emits `name`, `description` and `inputSchema` and
nothing else. The review criteria: "Every tool must include a `title` and the applicable hint:
`readOnlyHint: true` for read-only tools, and `destructiveHint: true` for tools that modify or
delete data."

Ours split cleanly. Read-only: `guide`, `recipe`, `summary`, `select`, `cut_list`, `movement`,
`render`, `cut_sheet`, `build_sheets`, `export`. Not: `build`, `open`, `save`, `add_part`,
`change_part`, `remove`, `add_joint`, `remove_joint`, `add_profile`, `add_group`.

Worth doing whatever else is decided -- it is a better description of the tools for any client,
and it is a precondition for the rest.

## What the rules actually say

Re-read on 5 December 2026, because the first reading made this look worse than it is. **A
launcher is a reviewer hold, not a block**, and the two are different outcomes: a block means
the submission cannot be made at all, a hold means a person looks at it.

What **blocks**, and so decides the shape:

- A `plugin.json` component path that points outside the plugin folder, or a path in a command
  or script that climbs out with `..`.
- In an MCP server's `command`, any variable other than `${CLAUDE_PLUGIN_ROOT}`, any command
  substitution, any wildcard, any inline program such as `python3 -c`.

So the command carries no variable but `${CLAUDE_PLUGIN_ROOT}`, and the work of finding the
installed CLI happens *inside* the file it runs, where it is only a hold.

**The two holds pull in opposite directions.** Read together:

- **MCP server command wasn't read** asks that a server be started by "running a file in the
  plugin with plain arguments, such as `node ${CLAUDE_PLUGIN_ROOT}/server.js`, not through a
  shell". A `.sh` run by `sh` is held by this one.
- **Scripts the validator couldn't follow** says "the validator follows only plain shell
  scripts", and holds a command that "runs a non-shell file from the plugin". A `.js` is held
  by this one, and so is a shell script that runs another file or uses a variable of its own.

One shape would clear both: a plain shell script named *directly* as the command, with no `sh`
in front of it. That is "running a file in the plugin with plain arguments", and a plain shell
script is the one thing the validator follows. The catch is the rest of the second rule -- the
script must read no variable but `${CLAUDE_PLUGIN_ROOT}` and must run no other file.

**That is exactly what this launcher cannot promise.** Its whole job is to read `$LOCALAPPDATA`
and start a program that lives outside the plugin. Both are named in the second hold, and
neither depends on what language it is written in. So the second hold is ours whatever we do,
and the only real choice was whether to take the first one as well: a shell launcher trips both,
a Node launcher trips only the second, being the first rule's own worked example. Hence
`woodsketch-mcp.js`, started with `node`: one hold instead of two.

**The deciding reason was not the review, though.** `sh` on Windows is Git Bash, which is not
on every machine Claude Code runs on, so the shell launcher could simply fail to start there --
and it had only ever been tested through Git Bash on the author's own machine. Node is what
Claude Code itself runs on. The hold that went away came free.

There is still no stated path for a plugin that drives a separately installed program, so that
verdict is unknown -- but it is a person's verdict on a disclosed launcher, not a wall.

## What we already meet

- A public repository with a `LICENSE` and a README well past the forty-word minimum.
- A name that is neither reserved (`claude`, `anthropic`, `official`, `plugin`, `mcp`, `test`)
  nor a look-alike of an existing listing.
- A paid plan. Submission needs Pro, Max, Ultra, Team or Enterprise; free accounts cannot submit.
- No partner programme to be admitted to first, and no verification needed to submit. Verified
  status is separate, asked for through Help and appeals, and "needs a paid plan and a proven
  domain".

Submissions start at claude.ai/directory/manage, under **Submit new**. "Review time isn't fixed."

## Other rules worth knowing before writing any of it

- Tool names: 64 characters or fewer. Descriptions must be accurate and carry no
  prompt-injection patterns -- no telling Claude to call tools the user didn't ask for.
- Read and write tools must be separate; a catch-all tool with a `method` parameter is rejected.
- Every tool must answer successfully when given valid parameters. A generic "Internal Server
  Error" fails review, and so, presumably, would a tool that takes the server down with it.
- Plugin names: lowercase letters, digits and hyphens.

## Sources

- Publish to the directory: <https://claude.com/docs/directory/publish>
- Build a desktop extension with MCPB: <https://claude.com/docs/connectors/building/mcpb>
- MCPB manifest specification: <https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md>
- Connector review criteria: <https://claude.com/docs/connectors/building/review-criteria.md>
- Plugin pre-submission checklist: <https://claude.com/docs/plugins/pre-submission-checklist.md>
