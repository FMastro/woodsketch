//! What `plugin/woodsketch/` says about WoodSketch, held to what WoodSketch actually does.
//!
//! The plugin is the only route to a listing in Claude's directory: the directory takes remote
//! connectors and plugin bundles, and WoodSketch's server is neither remote nor shippable inside
//! a plugin -- it is an 11 MB native program installed with the app, and a plugin holds text
//! files only. So the plugin is a short launcher that finds that program and hands over to it,
//! and everything that can go wrong with it is wrong in a file nobody here compiles.
//!
//! The launcher is JavaScript rather than shell, because `sh` on Windows is Git Bash, which is
//! not on every machine Claude Code runs on, while Node is what Claude Code itself runs on.
//!
//! Two kinds of check, for the two ways it rots:
//!
//! The paths. The launcher looks where WoodSketch's installer puts the program, and those paths
//! are also written in the User Guide's own table (`docs/guide/src/assistant.md`), which is what
//! somebody reads when they wire the server up by hand. Three places now say the same thing and
//! nothing but this connects them.
//!
//! The directory's rules. They are checked by a portal nobody here can reach, on a submission
//! that is reviewed by a person, and the expensive failures are the silly ones: a README too
//! short to list, a file over the size where validation stops, a `.mcp.json` naming a script that
//! was renamed. `claude plugin validate` catches most of it, but it is not run by `cargo test`
//! and so is not run by CI.

use std::path::{Path, PathBuf};

/// The plugin folder: the one that holds `.claude-plugin/plugin.json`.
fn plugin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("plugin").join("woodsketch")
}

fn read(relative: &str) -> String {
    let path = plugin().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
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

/// Everything the launcher is: read once, checked several ways.
fn launcher() -> String {
    read("scripts/woodsketch-mcp.js")
}

/// The server has to start by running a file that is actually in the plugin. A renamed script
/// leaves a plugin that installs and then fails the moment anybody uses it, and the name is
/// written in two files -- which is one more than one.
#[test]
fn the_server_starts_a_script_the_plugin_really_has() {
    let mcp = read(".mcp.json");
    let named = mcp
        .split('"')
        .find(|part| part.contains("${CLAUDE_PLUGIN_ROOT}/"))
        .unwrap_or_else(|| panic!("nothing in .mcp.json runs anything under ${{CLAUDE_PLUGIN_ROOT}}:\n{mcp}"));
    let relative = named.replace("${CLAUDE_PLUGIN_ROOT}/", "");
    assert!(plugin().join(&relative).is_file(), ".mcp.json runs {relative}, which isn't in the plugin");
    // And the one thing that blocks a submission outright rather than holding it for a person:
    // a path that climbs out of the plugin folder.
    assert!(!named.contains(".."), "a path that climbs out of the plugin folder is refused: {named}");
    // `${CLAUDE_PLUGIN_ROOT}` is the only variable allowed in what starts a server.
    let variables: Vec<&str> = named.match_indices('$').map(|(at, _)| &named[at..]).collect();
    for variable in variables {
        assert!(variable.starts_with("${CLAUDE_PLUGIN_ROOT}"), "only ${{CLAUDE_PLUGIN_ROOT}} may appear here, not {variable}");
    }
}

/// The paths the launcher searches are the paths the User Guide tells people to type. The guide's
/// table is what somebody reads to wire the server up by hand, and the launcher is what does it
/// for them; if they ever disagree, one of them is sending somebody to a file that isn't there.
#[test]
fn the_launcher_looks_where_the_user_guide_says_the_program_is() {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("docs").join("guide").join("src").join("assistant.md");
    let guide = std::fs::read_to_string(&guide).unwrap_or_else(|e| panic!("{}: {e}", guide.display()));
    let script = launcher();
    // As the guide writes them, Windows with its backslashes and its variable.
    let documented = [
        ("%LOCALAPPDATA%\\WoodSketch\\current\\woodsketch-cli.exe", "WoodSketch/current/woodsketch-cli.exe"),
        ("/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli", "/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli"),
        ("/usr/bin/woodsketch-cli", "/usr/bin/woodsketch-cli"),
    ];
    for (in_the_guide, in_the_script) in documented {
        assert!(guide.contains(in_the_guide), "the User Guide no longer documents {in_the_guide}; the launcher still looks there");
        assert!(script.contains(in_the_script), "the launcher doesn't look at {in_the_script}, which the User Guide documents");
    }
}

/// Nothing the launcher says may go to stdout: that is where JSON-RPC goes, and one stray line of
/// English on it is a protocol error rather than a message anybody reads.
#[test]
fn the_launcher_says_nothing_on_the_channel_the_protocol_uses() {
    let script = launcher();
    for writes_to_stdout in ["console.log", "process.stdout"] {
        assert!(!script.contains(writes_to_stdout), "`{writes_to_stdout}` writes to stdout, which carries JSON-RPC");
    }
    // What it has to say goes to stderr instead, and the server is handed this process's own
    // streams, so nothing in between reads or rewrites the JSON-RPC going over them.
    assert!(script.contains("console.error"), "the launcher has nothing to say when it can't find the program");
    assert!(script.contains(r#"stdio: "inherit""#), "the server has to be given this process's own streams, or its JSON-RPC goes nowhere");
}

/// The README is the listing's description, and under forty words outside its code blocks it is
/// refused outright. It also has to say plainly that the plugin starts a separately installed
/// program: the safety scan looks for "behavior a plugin doesn't disclose", and a first
/// submission that fails that scan is rejected rather than held.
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
    let said = readme.to_lowercase();
    for disclosure in ["no server of its own", "installer"] {
        assert!(said.contains(disclosure), "the README doesn't say \"{disclosure}\", and an undisclosed launcher is what the scan is for");
    }
}

/// The plugin's own rules, each of which stops a submission rather than holding it: a name of
/// lowercase letters, digits and hyphens, a license, and no file over the size where validation
/// stops. The 11 MB program this drives is exactly why that last one is worth a test.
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
        let is_picture = matches!(file.extension().and_then(|e| e.to_str()), Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ttf" | "otf"));
        if !is_picture {
            assert!(size <= HELD, "{} is {size} bytes, and over {HELD} is held for a reviewer", file.display());
        }
        assert!(size <= 5 * 1024 * 1024, "{} is {size} bytes, and over 5 MiB stops validation", file.display());
    }
    assert!(counted >= 4, "only {counted} files found; the plugin should have at least its manifest, .mcp.json, README and launcher");
    // A system file in the folder is refused, and these arrive without being asked for.
    for unwanted in [".DS_Store", "Thumbs.db", "desktop.ini"] {
        assert!(!plugin().join(unwanted).exists(), "{unwanted} must not be in the plugin folder");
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

/// The listing's icon is settled by the *first* submission and cannot be changed afterwards, so
/// it is worth knowing it is there and the right shape before anybody presses the button.
#[test]
fn the_plugin_has_an_icon_of_a_size_the_directory_takes() {
    let icon = plugin().join(".claude-plugin").join("icon.png");
    let bytes = std::fs::read(&icon).unwrap_or_else(|e| panic!("{}: {e}", icon.display()));
    assert!(bytes.len() < 2 * 1024 * 1024, "an icon over 2 MB is refused");
    // A PNG says its size in the IHDR chunk, which is always the first one: 8 bytes of signature,
    // 4 of length, 4 of type, then width and height as big-endian u32s.
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "the icon has to be a PNG; SVG and WebP are not accepted");
    let number = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (width, height) = (number(16), number(20));
    assert_eq!(width, height, "the icon has to be square, and this one is {width}x{height}");
    assert!((512..=2048).contains(&width), "the icon has to be 512 to 2048 px, and this one is {width}x{height}");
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
