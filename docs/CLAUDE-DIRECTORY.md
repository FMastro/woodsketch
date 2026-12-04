# Getting WoodSketch listed in Claude's directory

What it would take for WoodSketch to appear where people browse for capabilities in Claude,
rather than being something they wire up by hand. Researched 4 December 2026 against Anthropic's
own documentation; **this is a moving target and the rules below have already changed once**, so
check the sources at the end before acting on any of it.

Nothing here is built. `docs/BACKLOG.md` 5.2, 5.3 and 5.4 are the items.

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

## Three moves, only one of which is a listing

### 1. Ship a `.mcpb` with each release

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

### 2. A plugin bundle, which is the only route to an actual listing

And the checklist is hostile to what we are:

- "Include only text files... any other binary file, such as an `.ico`, `.pdf`, or `.zip` file or
  a compiled executable, is held" for a human reviewer.
- Every file under 256 KiB, 512 files at most, the repository under 50 MiB archived.
- The server must start "by running a file in the plugin with plain arguments", and "keep every
  file the server uses inside the plugin folder. People who install the plugin get only the
  plugin folder."
- Declared in `.mcp.json` with `command` and `args`, "not a `.mcpb` or `.dxt` bundle".

Our server is an 11 MB native binary that lives inside the user's app installation. It cannot go
in the plugin, and what the plugin starts would therefore live outside the plugin folder -- two
rules against us at once.

The honest shape is a **small text launcher** in the plugin that starts the installed
`woodsketch-cli` and relays its standard input and output, with the README saying so in as many
words. That matters because the security scan "looks for behavior a plugin doesn't disclose, such
as sending data elsewhere, running hidden code, or changing Claude's permission settings", and
"a first submission that fails the security scan is rejected". Disclosed plainly it is a launcher;
undisclosed it is the thing the scan exists to catch.

Expect it to be held for a person either way. There is no stated path for a plugin that drives a
separately installed program, so this is an experiment with an unknown verdict rather than a
procedure to follow.

### 3. Tool annotations, which every route wants

`tool()` in `apps/woodsketch-cli/src/mcp.rs` emits `name`, `description` and `inputSchema` and
nothing else. The review criteria: "Every tool must include a `title` and the applicable hint:
`readOnlyHint: true` for read-only tools, and `destructiveHint: true` for tools that modify or
delete data."

Ours split cleanly. Read-only: `guide`, `recipe`, `summary`, `select`, `cut_list`, `movement`,
`render`, `cut_sheet`, `build_sheets`, `export`. Not: `build`, `open`, `save`, `add_part`,
`change_part`, `remove`, `add_joint`, `remove_joint`, `add_profile`, `add_group`.

Worth doing whatever else is decided -- it is a better description of the tools for any client,
and it is a precondition for the rest.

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
