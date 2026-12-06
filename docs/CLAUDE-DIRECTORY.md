# Getting WoodSketch listed in Claude's directory

What it would take for WoodSketch to appear where people browse for capabilities in Claude,
rather than being something they wire up by hand. Researched 4 December 2026 against Anthropic's
own documentation; **this is a moving target and the rules below have already changed once**, so
check the sources at the end before acting on any of it.

Re-checked against the live checklists on 5 December 2026, which corrected two things written
here from the first reading -- see "What the rules actually say" below.

**v2.0.2 met directory policy, 6 December 2026: three files of text, no server and no
picture.** Scan passed, two warnings, neither blocking. v2.0.3 put the icon back, declared in
the manifest, and was refused in the same words; v2.0.4 is v2.0.2 again. **An unverified
organization's plugin can carry no image at all** -- see "And then it refused the icon". It
took six shapes to get here, and the last two of them were one experiment and its result. The plugin with a local MCP server was refused with three blocking findings and
one refusal, every one of them the same sentence -- the directory takes local code *only from
Verified organizations* -- so the server came out and a skill went in, and the same commit
validated with nothing blocking. Then the security scan refused v2.0.0 anyway, over a section
of the README that told the reader how to run the server the plugin no longer declared -- see
"The scan refused the prose too" and "And then it refused the icon" below. Read "What the portal
actually refused", then "The decision", then those two; together they supersede the reasoning under "Why this shape and not
another", which was about which reviewer *hold* to accept, and holds turned out not to be the
question at all.

Still open: Verified status, which is what would let the MCP server go back into the same
folder.

## What we would be submitting

One plugin, `plugin/woodsketch/`, three files and 8.6 KB of them, every byte of it text.
`claude plugin validate` passes it with one warning it is right to ignore (`ICON_MISSING`; see
"And then it refused the icon"). **It ships a skill, no server and no picture**, for the
reasons in "The decision" and the two sections after it.

| File | What it is |
|---|---|
| `.claude-plugin/plugin.json` | Name, version, description, author, licence, and the three listing links (documentation, support, privacy). **No `network`**: it was there to declare that the plugin reaches no host, and the validator refuses every field outside its own list |
| `skills/woodsketch/SKILL.md` | The whole plugin: where `woodsketch-cli` is, how a recipe is written, the commands, and the two dangers |
| `README.md` | The listing's description. Says in as many words that the plugin carries no program of its own and runs one the installer already put there |

### Why this shape and not another

**It cannot carry the server.** `woodsketch-cli` is an 11 MB native binary and a plugin's files
stop validation above 5 MiB. So the plugin finds the copy WoodSketch's own installer left behind.
That is the whole design, and everything else follows from it.

**The launcher is JavaScript, started by `node`.** The command in `.mcp.json` may hold no
variable but `${CLAUDE_PLUGIN_ROOT}`, no command substitution and no wildcard -- those *block* a
submission. Finding an installed program needs `$LOCALAPPDATA` on Windows, so that work happens
inside the file the command runs. `node ${CLAUDE_PLUGIN_ROOT}/scripts/woodsketch-mcp.js` is the
docs' own worked example for starting a local server, and Node is what Claude Code itself runs
on -- unlike `sh`, which on Windows is Git Bash and is on nobody's machine by default.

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
  change the icon." So the icon wants to be right *before* the first submission -- and that
  moment has passed, v2.0.0 having carried one. Whatever the listing shows cannot now be
  changed, which is half the argument of the last section.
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

## What the portal actually refused

The submission form validated `main @ 2d327fd` on 6 December 2026: **5 of 7 checks passed**, with
Manifest schema and Directory lints failing. Three blocking findings, one refusal, three warnings.
Everything written above about *holds* was answering the wrong question -- a hold is a person
reading it, and the portal never got that far.

| Code | What it says | Ours? |
|---|---|---|
| `LOCAL_CODE_MCP_SERVER` | The directory takes a server that runs on the user's computer only from a Verified organization | **Inherent.** A stdio server is what WoodSketch is. The stated alternative is a server at a public URL, which this is not and cannot be |
| `LOCAL_CODE_FILE_TYPE` | The directory takes scripts and programs only from a Verified organization | **Inherent.** `scripts/woodsketch-mcp.js` is the launcher. The listed escapes -- rename it, move prose to `requirements/`, put instructions in `skills/` -- are for a file that merely *resembles* code |
| `LOCAL_CODE_UNKNOWN_KEY` | Fields outside the allowed list are taken only from a Verified organization | **Fixed.** `network: { hosts: [] }` was the only one. It declared something true and nothing reads it |
| `COMMAND_SCRIPT_NOT_FOLLOWED` | Will be refused: only a Verified organization may run a command from a local MCP server | **Inherent**, and the same cause again |

So one of the four was a real mistake of ours and the other three are one sentence repeated:
**the directory does not take local code from an unverified organization.** No arrangement of
these five files changes that, because the thing being refused is the category, not the writing.
Even the narrow path the fourth finding offers a Verified organization -- "a plain shell script
with no variable but `CLAUDE_PLUGIN_ROOT` ... a file that script runs in turn isn't followed" --
is closed to this launcher twice over, and closed for the reasons already written above. What
rescues it is the sentence after: **"A Verified organization can also leave the scripts as they
are."** Verification is not one more gate on the way; it is the whole of the difference.

**`claude plugin validate` asks for the very field the portal refuses.** With `network` gone it
still passes, but it now prints "Hosts not declared: list what these parts reach under
`network.hosts` in plugin.json". The local command and the portal are two different checks and
this is the one place they are known to contradict each other; the portal is the one that
decides, so the field stays out and `the_manifest_carries_no_field_the_directory_has_not_accepted`
keeps it out.

**The `UNKNOWN_KEY` warning on `documentationUrl` and `supportUrl` cannot be cleared and should
not be.** The plugins reference (<https://code.claude.com/docs/en/plugins-reference>) lists both
under *Directory listing fields*, together with `icon`, `privacyPolicyUrl` and
`termsOfServiceUrl`, and annotates each "Claude Code doesn't read it". The warning is that
annotation read back: having the field is what produces it. Removing them would clear the
warning by removing the listing's Documentation and Support links, which is the whole point of
putting them there. Leave it yellow.

**And the reference documents `network` while the portal refuses it.** The field is real --
"The hosts your plugin reaches", Claude Code v2.1.328 or later -- and the directory still counts
it as a field outside the allowed list and blocks on it. Two checks, two answers; the portal is
the one that decides whether anything gets listed, so it stays out. That is the second known
contradiction between the tooling and the portal, after `network.hosts` above, and both run the
same way: believe the portal.

The three warnings need nothing. `documentationUrl` and `supportUrl` are read by the directory
for the listing and ignored by Claude Code, which is exactly what they are for. And "not on
claude.ai" says a stdio server runs in Claude Code and Cowork, which is where this one belongs.

The icon "passed without a code check", meaning a PNG was not read as code. **Read here as a
note and not a fault, which was wrong**: validation does let it through, and the directory
policy step that runs after refuses what validation could not read. It is the finding that
failed v2.0.1, and the last section below is about it.

**So the submission waits on Verified status.** How to ask for it is the next section. Until it
is granted, the two routes that already work are the ones to point people at:
`/plugin install woodsketch --marketplace FMastro/woodsketch` from the repository, and the
`.mcpb` bundles for Claude Desktop. Neither goes through the directory.

## The decision: ship the skill first, put the server back when Verified

Taken 6 December 2026, with the submission sitting at two blocking findings and one refusal and
no way to clear any of them.

**The directory accepts Markdown.** Its own refusal says so: "To ship a skill or instructions for
Claude, put them in `skills/`." So a plugin that is one skill and no server trips none of the
three findings and can be submitted today, verified or not.

What that buys beyond a listing is a submission that **exists**, which is most likely what the
Help and appeals page needs before it will show anything. Four attempts to find "Request
verified" came up empty, and the simplest theory left is that the page has nothing to offer an
account with no submissions on it.

**What it costs is the session, and only the session.** `woodsketch-cli` already exposes every
piece of work the MCP server does -- `build`, `summary`, `recipe`, `schema`, `guide`, `select`,
`cutlist`, `cutsheet`, `buildsheets`, `movement`, `export`, `render` -- so the commands all
survive. What does not is `mcp::Session`: which drawing is open, `changed_underneath` refusing an
edit that would write over what somebody just did by hand in the app, `why_not_edit` refusing one
whose read-back loses geometry, and progress on a long build. The skill names both dangers and
tells Claude to build to a new file and compare, which is an instruction where there used to be a
refusal. That is weaker, and it is the real price.

**And it is reversible.** A submission's repository and folder are fixed once submitted; its
contents are not. So `.mcp.json` and the launcher go back into `plugin/woodsketch/` the day the
organization is Verified, and the listing gains the server without being resubmitted.

Four tests guard the shape, because putting any of it back is one line, passes everything else,
and is refused in a portal weeks later: `every_file_is_a_type_the_directory_accepts`,
`the_plugin_declares_no_mcp_server_of_its_own`,
`nothing_in_the_plugin_tells_anybody_to_add_an_mcp_server`, and
`the_plugin_carries_no_picture_for_the_directory_to_refuse`.

The server is unaffected everywhere else: `woodsketch-cli mcp` is one line of configuration, and
the `.mcpb` bundles are how anybody installs the twenty tools into Claude Desktop.

## The scan refused the prose too

v2.0.0 passed validation, was submitted, and was refused by the security scan a few minutes
later:

> Text in your plugin tells Claude or the user to add an MCP server that the plugin does not
> declare, so its tools could not be reviewed. If the server has a fixed https address, declare
> it in the plugin, or point to your connector in the Claude directory. If it runs on the user's
> machine, remove the step: only a Verified organization's plugin can include a local server.

The cause was a README section, "Driving it over MCP instead", naming `woodsketch-cli mcp` and
the `.mcpb` bundles. Every word of it was true and both still ship. But a plugin that declares
no server cannot have that server's tools reviewed, so telling anybody to add it is the same
finding as shipping it -- the rule reaches the prose, not just the files.

**So the word is out of the plugin entirely**, which is what
`nothing_in_the_plugin_tells_anybody_to_add_an_mcp_server` holds: no file under
`plugin/woodsketch/` may contain "mcp" while no server is declared. Blunt on purpose, like the
file-type test beside it, because the question is not whether a sentence reads as an
instruction -- nobody here can run that judgement, and the portal's is the only one that counts.

Where it belongs instead is the User Guide (`docs/guide/src/assistant.md`), which carries the
configuration for Claude Desktop and Claude Code, and which the plugin's README links. Nothing
was lost; it moved one click away.

## And then it refused the icon

v2.0.1 cleared the MCP finding -- the portal marks v2.0.0's "resolved" the moment the new
version lands, which is how you know a fix took. The security scan passed in two minutes. One
thing was left, and it was `.claude-plugin/icon.png`:

> **Images or fonts that can't be checked.** Remove the images and fonts the plugin doesn't
> need, or keep them as they are in the live version.

The validation step above it had already said what the cause was, in a line read here as
harmless: "1 well-formed image or font file(s) were let through without being read as code
(their printable text was still screened)". Validation lets a picture through with a note, and
the policy step then refuses what validation could not read. **A PNG cannot be read as code by
construction**, so there is no manifest wording that makes one checkable -- and of the two
remedies offered, only the first is open to a first submission, the second needing a live
version to have kept the file from.

So the icon came out and the plugin is three files of Markdown and JSON. The listing loses its
picture. That is a real cost, and it is the cheapest one left: the alternative is not being
listed. **v2.0.2 met directory policy with that one change**, which is the whole of what the
four shapes were for.

**v2.0.3 put it back and was refused in the same words, which settles what the rule is.**
The reading worth testing was that "remove the images and fonts the plugin **doesn't need**"
meant an icon nothing points at -- v2.0.0 and v2.0.1 both shipped the file undeclared. So
v2.0.3 added `"icon": "./.claude-plugin/icon.png"`, making it a file the plugin demonstrably
needs.

The portal took the field without complaint and refused the picture anyway:

> **Field from another tool's manifest.** The plugin directory reads 'icon' for the listing;
> Claude Code itself ignores it at load time. No action needed.
>
> **Images or fonts that can't be checked.** Remove the images and fonts the plugin doesn't
> need, or keep them as they are in the live version.

So the headline is the rule and the remedy is only a hint at it: **the test is whether the file
can be read, and a picture never can.** An unverified organization's plugin can carry no image
at all, declared or not, PNG or JPEG. v2.0.4 is v2.0.2 again, and this is the fourth and last
thing on the same list as the native binary, the Node launcher, the server declaration and the
sentence describing a server.

The one thing that might still be true, and that nothing here can test: the portal says the
listing icon "may become the listing icon only once: the first time the plugin is saved or
submitted", and v2.0.0 carried one. If that capture happened, the listing has its icon already
and none of this cost anything but four scans.

**And this is the third contradiction between the tooling and the portal.** `claude plugin
validate` now reports `ICON_MISSING` and tells you to "add a square PNG to the plugin folder at
.claude-plugin/icon.png" -- the exact file directory policy had just refused. It is a warning
and the validation still passes ("these plugin directory checks do not change the result
below"), so it can be left standing. The rule holds for the third time: **believe the portal.**

## A refused version is paid for later

v2.0.4 passed its security scan and then sat waiting, with the portal saying:

> Submitted. The security scan passed, and the directory-policy check hasn't finished yet.
> Nothing to do on your side. **After an earlier version was refused or flagged, the check can
> wait from minutes to about a week.**

Every earlier version here came back in two to four minutes. So a plugin with refusals behind
it is queued differently from one without, and the bill for iterating arrives at the end rather
than as you go. Four refusals bought four facts that could not have been read anywhere -- but
the cheaper order was to get the shape right first and submit once, and the way to do that is
this file.

## How to become a Verified organization

Researched 6 December 2026. The route exists, it is short, and it is the only thing standing
between this plugin and a listing.

**The documented steps**, from <https://claude.com/docs/directory/publish>:

1. An **Owner** of the account opens <https://claude.ai/directory/manage>.
2. On the **Submissions** page, choose **Help and appeals**, then **Request verified**.
3. Name the plugin in the request.
4. A person at Anthropic decides. Watch the portal for the answer.

The page gives exactly two requirements -- a paid plan and a proven domain -- and says the
request is "separate from the label on a connector listing". WoodSketch has both: the account is
paid (submission already needs Pro or better) and woodsketch.net is ours.

**What the page does not say**, and nobody should assume: whether a registered company is
needed, whether an individual on Pro or Max qualifies, how a domain is proven, how long it
takes, or what happens to a refused request. Those are all unanswered, so the request itself is
how we find out.

### What the rest of the world has found

`anthropics/claude-plugins-official#7024` -- "Plugin directory: how can an organization become
Verified?" -- was opened 6 November 2026 and has 43 comments from plugin authors in the same
position, almost all of them one-person projects. **Nobody from Anthropic has replied in the
thread.** Four things in it are worth knowing before filing:

- **The rule arrived suddenly, around 5 November 2026.** Several authors report versions that
  passed on 6 November and were refused on 7 November with no change to the code. Ours was never
  going to pass; we simply arrived after the wall went up.
- **Verifying a domain in Claude's own settings is not the same thing.** One author verified
  theirs on 7 November and the next push was refused identically. Domain proof is a requirement
  of the request, not a substitute for it.
- **Emailing `directory@anthropic.com` went unanswered** for everyone in the thread who tried.
  The portal request is the route; email is not.
- **The self-serve request is new.** As late as 10 November the portal had no such step and
  support was telling people there was no application. It appeared around 24 November, which is
  why older advice -- including the first version of this file -- says verification wasn't
  needed.

No one in the thread has yet reported being granted it, so the wait is unmeasured.

### One more thing the publish page settles

The directory has **deprecated desktop-extension (`.mcpb`) listings** and says a local MCP server
reaches the directory only inside a plugin bundle. That costs us nothing -- the `.mcpb` files
were built for installing into Claude Desktop directly, which still works -- but it does close
off the idea of listing the bundle instead of the plugin. The plugin really is the only route.

## What we already meet

- A public repository with a `LICENSE` and a README well past the forty-word minimum.
- A name that is neither reserved (`claude`, `anthropic`, `official`, `plugin`, `mcp`, `test`)
  nor a look-alike of an existing listing.
- A paid plan. Submission needs Pro, Max, Ultra, Team or Enterprise; free accounts cannot submit.
- No partner programme to be admitted to first. Verification is not needed to *submit* -- the
  form takes the submission either way -- but it is needed to **pass**, for any plugin shaped
  like this one. It is asked for through Help and appeals and "needs a paid plan and a proven
  domain", both of which WoodSketch has (woodsketch.net).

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
