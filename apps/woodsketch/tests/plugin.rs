//! What `plugin/woodsketch/` says about WoodSketch, held to what WoodSketch actually does.
//!
//! The plugin is the only route to a listing in Claude's directory, and its shape is decided by
//! two rules it cannot argue with. A plugin's files stop validation above 5 MiB and WoodSketch's
//! server is an 11 MB native binary, so the server cannot travel inside it. And since about
//! 5 November 2026 the directory takes a local MCP server, or any file that is not text or a
//! picture, **only from a Verified organization** -- so until this one is verified the plugin
//! carries neither. What it carries is a skill: a page of Markdown telling Claude how to drive
//! `woodsketch-cli`, which the person's own machine already has.
//!
//! Three kinds of check, for the three ways it rots:
//!
//! The paths. The skill tells Claude where WoodSketch's installer puts the program, and those
//! paths are also in the User Guide's own table (`docs/guide/src/assistant.md`), which is what a
//! person reads when they wire the server up by hand. Two files say the same thing and nothing
//! but this connects them.
//!
//! The file types. Putting a shell script, a picture or a `.mcp.json` back is a one-line change that passes
//! every other test here and silently makes the plugin unlistable again. That is what
//! `every_file_is_a_type_the_directory_accepts` and its two neighbours are for, because the refusal
//! happens in a portal nobody here can reach, weeks after the commit that caused it.
//!
//! The listing's own rules: a README too short to list, a file over the size where validation
//! stops, a field the validator refuses. `claude plugin validate` catches some of it, but it is
//! not run by `cargo test` and so is not run by CI.

use std::path::{Path, PathBuf};

/// The plugin folder: the one that holds `.claude-plugin/plugin.json`.
fn plugin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("plugin").join("woodsketch")
}

/// A file of the plugin, with its line endings settled.
///
/// Settled because this repository is worked on from Windows, where git checks a text file out
/// with CRLF unless told otherwise, and these tests read the front matter and the headings by
/// hand. `the_skill_the_plugin_ships_is_one_claude_can_load` looked for `"---\n"` and so passed
/// on every machine here and failed only on CI's Windows runner, where a fresh checkout has
/// `"---\r\n"` -- the one place nobody looks until main goes red. Claude's own loader does not
/// care, and nor should a test about what the file says: `.gitattributes` now keeps the plugin
/// LF on the way out, and this keeps the tests honest whatever arrives.
fn read(relative: &str) -> String {
    let path = plugin().join(relative);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace("\r\n", "\n")
}

/// The value of a `"key": "value"` string, as a crude but sufficient reader: these files are
/// written by hand here and never generated, so they are always the shape this expects.
fn value(json: &str, key: &str) -> String {
    let at = json.find(&format!("\"{key}\"")).unwrap_or_else(|| panic!("no \"{key}\" in the file"));
    let rest = &json[at + key.len() + 2..];
    let opens = rest.find('"').unwrap_or_else(|| panic!("nothing after \"{key}\""));
    let rest = &rest[opens + 1..];
    rest[..rest.find('"').expect("an unterminated string")].to_owned()
}

/// The one thing the plugin ships.
fn skill() -> String {
    read("skills/woodsketch/SKILL.md")
}

/// A skill is only loaded if Claude can read its front matter, and it is only *reached* if the
/// description says when to use it. A skill with no description is a file nobody ever opens.
#[test]
fn the_skill_the_plugin_ships_is_one_claude_can_load() {
    let skill = skill();
    let front = skill.strip_prefix("---\n").expect("a skill starts with its front matter");
    let front = &front[..front.find("\n---").expect("unterminated front matter")];
    assert!(front.contains("name: woodsketch"), "the skill's name has to match its folder:\n{front}");
    let at = front.find("description:").expect("a skill with no description is never reached");
    let description = front[at..].trim();
    // Long enough to say when to use it, short enough to be carried every session.
    assert!(description.len() > 120, "the description is {} characters; it has to say when to use the skill", description.len());
    assert!(description.len() < 1600, "the description is {} characters, which is too much to carry every session", description.len());
    // It has to say the app is needed, or Claude takes the job on with nothing to do it with.
    assert!(skill.to_lowercase().contains("woodsketch installed"), "the skill must say WoodSketch has to be installed");
}

/// The paths the skill sends Claude to are the paths the User Guide tells people to type. The
/// guide's table is what somebody reads to wire the server up by hand, and the skill is what
/// Claude reads; if they ever disagree, one of them is sending somebody to a file that isn't
/// there.
#[test]
fn the_skill_looks_where_the_user_guide_says_the_program_is() {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("docs").join("guide").join("src").join("assistant.md");
    let guide = std::fs::read_to_string(&guide).unwrap_or_else(|e| panic!("{}: {e}", guide.display()));
    let skill = skill();
    let documented =
        ["%LOCALAPPDATA%\\WoodSketch\\current\\woodsketch-cli.exe", "/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli", "/usr/bin/woodsketch-cli"];
    for path in documented {
        assert!(guide.contains(path), "the User Guide no longer documents {path}; the skill still sends Claude there");
        assert!(skill.contains(path), "the skill doesn't mention {path}, which the User Guide documents");
    }
    // And it must never try to install the app when it finds none of them.
    let said = skill.to_lowercase();
    for installing in ["npm install", "brew install", "apt-get", "winget install"] {
        assert!(!said.contains(installing), "the skill must never install WoodSketch itself, and it says {installing:?}");
    }
}

/// Every file here has to be a type the directory accepts. The checklist says "Markdown, text,
/// JSON, YAML, or a PNG, JPEG, GIF, WebP, or ICO image" -- but the picture half of that sentence
/// did not survive contact with the portal (see the test below that used to check the icon), so
/// the list here is the text half alone. Anything else is `LOCAL_CODE_FILE_TYPE`, which blocks a
/// submission from an organization that is not Verified, and a `.sh`, `.js` or `.py` dropped in
/// here would pass every other test in this file and be refused in a portal weeks later.
#[test]
fn every_file_is_a_type_the_directory_accepts() {
    const ACCEPTED: [&str; 5] = ["md", "txt", "json", "yaml", "yml"];
    for file in walk(&plugin()) {
        let kind = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        assert!(ACCEPTED.contains(&kind), "{} is a .{kind}, which the directory accepts only from a Verified organization", file.display());
    }
}

/// The other half of the same rule: a local MCP server is `LOCAL_CODE_MCP_SERVER`, blocking for
/// the same reason, and `.mcp.json` is how one gets declared. It lived here until the directory
/// refused it, so this is the test that notices it coming back.
#[test]
fn the_plugin_declares_no_mcp_server_of_its_own() {
    assert!(!plugin().join(".mcp.json").exists(), ".mcp.json declares a local MCP server, which is refused unless the organization is Verified");
    let manifest = read(".claude-plugin/plugin.json");
    assert!(!manifest.contains("mcpServers"), "the manifest declares an MCP server, which is refused unless the organization is Verified");
}

/// The third turn of the same screw, and the one that failed v2.0.0 after the scan: declaring no
/// server is not enough, because "text in your plugin tells Claude or the user to add an MCP
/// server that the plugin does not declare, so its tools could not be reviewed". The README had a
/// section naming `woodsketch-cli mcp` and the `.mcpb` bundles. Both are true and both still
/// ship; what cannot travel inside the plugin is the instruction. So the word itself is out --
/// with no server declared there is nothing the plugin's own text can say about one that the
/// directory will read as anything but a step to follow. The User Guide is where it belongs, and
/// the README links there.
#[test]
fn nothing_in_the_plugin_tells_anybody_to_add_an_mcp_server() {
    for file in walk(&plugin()) {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let said = text.to_lowercase();
        assert!(!said.contains("mcp"), "{} says \"mcp\", and a plugin declaring no server is refused for telling anyone to add one", file.display());
    }
}

/// The README is the listing's description, and under forty words outside its code blocks it is
/// refused outright. It also has to say plainly what the plugin runs on the person's machine:
/// the safety scan looks for "behavior a plugin doesn't disclose", and a first submission that
/// fails that scan is rejected rather than held.
#[test]
fn the_readme_is_long_enough_to_list_and_says_what_the_plugin_does() {
    let readme = read("README.md");
    let mut outside_code = String::new();
    let mut fenced = false;
    for line in readme.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            outside_code.push_str(line);
            outside_code.push(' ');
        }
    }
    let words = outside_code.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).count();
    assert!(words >= 40, "the README has {words} words outside its code blocks, and under 40 is refused");
    // Collapsed, because the README is wrapped at 98 columns and a phrase that happens to
    // straddle a line break is still the README saying it.
    let said = readme.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    for disclosure in ["no program of its own", "installs nothing", "installer"] {
        assert!(said.contains(disclosure), "the README doesn't say \"{disclosure}\", and what a plugin doesn't disclose is what the scan is for");
    }
}

/// A field the validator doesn't know is refused, however true it is: the directory takes
/// "fields outside the allowed lists only from Verified organizations". `network: { hosts: [] }`
/// said the plugin reaches no host, which is so, and was one of the four findings that failed
/// the submission of 2d327fd. The list below is therefore not what the rules allow -- nobody
/// here can read that list -- but what the portal has actually accepted, which is the only form
/// of the question this repository can answer.
#[test]
fn the_manifest_carries_no_field_the_directory_has_not_accepted() {
    // `privacyPolicyUrl` is named by the portal itself, in the text of the `UNKNOWN_KEY` warning
    // that `documentationUrl` and `supportUrl` raise, as a listing field only the directory reads.
    const ACCEPTED: [&str; 11] =
        ["name", "displayName", "version", "description", "author", "homepage", "documentationUrl", "supportUrl", "privacyPolicyUrl", "repository", "license"];
    // Plus the ones the checklist writes out as allowed beside what Claude Code reads.
    const ALSO_ALLOWED: [&str; 5] = ["keywords", "categories", "tags", "contributors", "_comment"];
    let manifest = read(".claude-plugin/plugin.json");
    // The file is written by hand and always this shape, as `value` above already relies on: a
    // top-level field is a quoted name at one level of indentation.
    for line in manifest.lines() {
        let Some(rest) = line.strip_prefix("  \"") else { continue };
        let Some(field) = rest.split('"').next() else { continue };
        assert!(
            ACCEPTED.contains(&field) || ALSO_ALLOWED.contains(&field),
            "{field:?} is not a field the directory has accepted; it is refused unless the organization is Verified"
        );
    }
}

/// The plugin's own rules, each of which stops a submission rather than holding it: a name of
/// lowercase letters, digits and hyphens, a license, and no file over the size where validation
/// stops.
#[test]
fn the_plugin_meets_the_limits_a_submission_is_checked_against() {
    let manifest = read(".claude-plugin/plugin.json");
    let name = value(&manifest, "name");
    assert!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "a plugin name is lowercase letters, digits and hyphens: {name:?}"
    );
    for reserved in ["claude", "anthropic", "official", "plugin", "mcp", "test"] {
        assert_ne!(name, reserved, "{reserved:?} is a reserved plugin name");
    }
    // A LICENSE file in the plugin folder, or `license` in the manifest. We do the second.
    assert!(!value(&manifest, "license").is_empty() || plugin().join("LICENSE").is_file(), "a plugin with no license is not listed");
    // Over 5 MiB stops validation; over 256 KiB for anything that isn't an image or a font is
    // held for a person. Both are worth staying under, so the tighter one is the one checked.
    const HELD: u64 = 256 * 1024;
    let mut counted = 0;
    for file in walk(&plugin()) {
        counted += 1;
        let size = file.metadata().expect("a file that was just listed").len();
        // Every file here is text, so the picture allowance the limit carves out never applies.
        assert!(size <= HELD, "{} is {size} bytes, and over {HELD} is held for a reviewer", file.display());
    }
    assert!(counted >= 3, "only {counted} files found; the plugin should have at least its manifest, README and skill");
    // A system file in the folder is refused, and these arrive without being asked for.
    for unwanted in [".DS_Store", "Thumbs.db", "desktop.ini"] {
        assert!(!plugin().join(unwanted).exists(), "{unwanted} must not be in the plugin folder");
    }
}

/// This test used to check that the icon was square, a PNG and the right size. It now checks
/// that there is no icon, which is this plugin's whole story in one reversal.
///
/// Directory policy refused v2.0.1 over `.claude-plugin/icon.png` and nothing else. Validation
/// had passed it with a note -- "1 well-formed image or font file(s) were let through without
/// being read as code (their printable text was still screened)" -- and the policy step then
/// refused what validation could not read, under "Images or fonts that can't be checked". A PNG
/// cannot be read as code by construction, so no wording of the manifest makes one checkable,
/// and of the two remedies offered only one is open to a first submission: "remove the images
/// and fonts the plugin doesn't need". The other, "keep them as they are in the live version",
/// needs a live version to have kept them from.
///
/// **v2.0.3 tested the other reading and lost.** The refusal says "the images the plugin
/// doesn't need", so the icon went back in with `"icon": "./.claude-plugin/icon.png"` in the
/// manifest, making it a file the plugin demonstrably needs. The portal accepted the *field*
/// without complaint -- "the plugin directory reads 'icon' for the listing ... no action
/// needed" -- and refused the *picture* in the same words as before. So the test is
/// checkability and nothing else, and no plugin from an unverified organization can carry an
/// image at all. That is settled; do not spend another version on it.
///
/// So the plugin is three files of text and carries no picture at all. The listing loses its
/// icon, and that is the cheapest cost left on the table.
#[test]
fn the_plugin_carries_no_picture_for_the_directory_to_refuse() {
    for file in walk(&plugin()) {
        let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        // Every file is text, so every byte of one is. A picture fails on its first.
        assert!(std::str::from_utf8(&bytes).is_ok(), "{} is not text, and the directory refuses what its validator cannot read as code", file.display());
    }
    assert!(!plugin().join(".claude-plugin").join("icon.png").exists(), "the icon was refused by directory policy, so putting it back is a refused submission");
}

/// The marketplace at the repository root is what makes `/plugin install` work from the repo
/// today, without waiting for a listing. Its entry has to point at the plugin that exists.
#[test]
fn the_marketplace_points_at_the_plugin_and_calls_it_the_same_thing() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let market = root.join(".claude-plugin").join("marketplace.json");
    let market = std::fs::read_to_string(&market).unwrap_or_else(|e| panic!("{}: {e}", market.display()));
    let source = value(&market, "source");
    let at = root.join(source.trim_start_matches("./"));
    assert!(at.join(".claude-plugin").join("plugin.json").is_file(), "the marketplace's source is {source}, which holds no plugin");
    // The name it is listed under and the name the plugin calls itself have to agree, or
    // `/plugin install <name>` installs nothing.
    let listed = value(&market, "plugins");
    let itself = value(&read(".claude-plugin/plugin.json"), "name");
    assert!(market.contains(&format!("\"name\": \"{itself}\"")), "the marketplace lists {listed:?} but the plugin calls itself {itself:?}");
}

/// Every file in a folder, however deep, including the dotted ones.
fn walk(at: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![at.to_owned()];
    while let Some(folder) = todo.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display())) {
            let path = entry.expect("a readable entry").path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}
