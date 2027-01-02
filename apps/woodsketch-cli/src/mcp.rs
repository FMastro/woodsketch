//! `woodsketch-cli mcp`: WoodSketch as a Model Context Protocol server on stdin/stdout, so Claude
//! and other assistants can design with it. One drawing is kept between calls, with its recipe:
//! build it from a recipe (or open a file, read back as one), change it a piece at a time (add,
//! change or remove a part, a joint, a profile), check it (summary, cut list, wood movement, a
//! picture), and save it or write the shop sheets. Messages are JSON-RPC 2.0, one per line. The
//! guide and the recipe's JSON Schema are resources too, and there's a prompt to start a design.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};
use woodsketch_doc::recipe::{self, GroupSpec, JointSpec, PartSpec, ProfileSpec, Recipe, StockSpec};
use woodsketch_doc::{Document, cutlist};

/// The protocol version answered when a client asks for one this doesn't know.
const PROTOCOL: &str = "2025-06-18";

/// What's kept between calls: the drawing, and the recipe that builds it.
#[derive(Default)]
pub struct Session {
    pub drawing: Option<Document>,
    pub recipe: Option<Recipe>,
    /// The drawing's file, once `open` or `save` has named one. Knowing it is what makes
    /// watching work: each edit is written straight back, and the app reloads what it sees.
    pub path: Option<std::path::PathBuf>,
    /// Exactly what was last written to (or read from) `path`. Compared against the file before
    /// an edit overwrites it, so work done in WoodSketch meanwhile isn't thrown away. The text
    /// rather than a timestamp, so saving an unchanged drawing in the app doesn't look like an
    /// edit, and so no clock is involved.
    written: Option<String>,
    /// Why an edit would do harm here, if it would: the drawing was read back as a recipe that
    /// lost something, or is so big that rebuilding it from that recipe takes tens of minutes.
    /// Every edit rebuilds and then saves, so either way the drawing that lands back in the
    /// file is not the one that was opened. Set by `open`, cleared by `open ... "anyway": true`
    /// and by `build`, whose recipe *is* the drawing.
    refuse_edits: Option<String>,
}

/// Why an edit to this drawing would do harm, if it would: reading it back as a recipe **lost
/// something**, either because the read-back said so (`notes`) or because building the recipe
/// again and measuring what came out said so (`differences`, from `woodsketch_doc::roundtrip`).
///
/// Every edit rebuilds the drawing from its recipe and writes the result back, so whatever the
/// recipe couldn't say is gone from the file the moment anything is changed. An imported
/// drawing of a back yard came back 8 5/8" shorter, and nobody would have known until they
/// opened it next.
///
/// The two reasons are not the same guard, and the second is why the first isn't enough on its
/// own: a note is somebody having thought of a loss in advance, and the measurement is what
/// catches the loss nobody thought of. That yard had both -- edges with no faces (now noted)
/// and paint on 87,885 individual faces (which a recipe has nowhere to put, so there is nothing
/// for a note to be written from).
///
/// It is a refusal rather than a warning because an edit here is not a step anybody watches:
/// one call rebuilds and saves. `open` with `"anyway": true` says yes, I know.
///
/// Size is deliberately *not* a reason. It was, while every edit copied and re-flattened the
/// whole drawing once per part and that same drawing took 37 minutes to rebuild; with
/// `Document::start_building` it takes a second, and a guard that refused it would now be
/// refusing something that works.
fn why_not_edit(notes: &[String], differences: &[String]) -> Option<String> {
    let reasons: Vec<&str> = notes.iter().chain(differences).map(String::as_str).collect();
    if reasons.is_empty() {
        return None;
    }
    Some(format!(
        "Reading it back as a recipe and building it again doesn't give the same drawing, and an edit would rebuild from that recipe and save the result over the original, so the difference would go out to the file: {}. Change it in the WoodSketch app instead, or `open` it again with \"anyway\": true if losing that is fine.",
        reasons.join("; ")
    ))
}

/// Why this session mustn't write to its file, if it mustn't: someone has changed it since the
/// session last wrote or read it. `None` means writing is safe (or there's nothing to compare).
fn changed_underneath(session: &Session) -> Option<String> {
    let path = session.path.as_deref()?;
    let ours = session.written.as_deref()?;
    match std::fs::read_to_string(path) {
        // The same bytes: ours, or saved again in WoodSketch without changing anything.
        Ok(theirs) if theirs == ours => None,
        Ok(_) => Some(format!(
            "{} has changed since this session last wrote it, so something else (WoodSketch, most likely) has edited the drawing. Nothing was changed here, so neither version is lost yet. Use `open` on it to take those changes and carry on from them, or `save` to that path to overwrite them with this session's drawing.",
            path.display()
        )),
        Err(e) => Some(format!(
            "{} can't be read ({e}), so this session won't write over whatever is there. Use `save` to that path to write this session's drawing, or `open` another file.",
            path.display()
        )),
    }
}

/// Whether `path` is a WoodSketch drawing, and so somewhere edits can be written back to. A
/// SketchUp model or a recipe `.json` is something to read: writing drawing JSON over a `.skp`
/// would destroy it, which is why the app treats one as a new unsaved drawing as well.
fn is_drawing(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    matches!(ext.as_deref(), Some("woodsketch" | "scraft"))
}

/// Save the drawing to `path` and remember what was written, so [`changed_underneath`] can tell
/// later whether it's still ours.
fn save_remembering(session: &mut Session, path: &Path) -> Result<(), String> {
    let doc = session.drawing.as_ref().ok_or("No drawing to save.")?;
    let text = woodsketch_doc::file::to_string(doc.scene());
    woodsketch_doc::file::write_safely(path, &text).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
    session.written = Some(text);
    Ok(())
}

pub fn serve() {
    let mut session = Session::default();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(e) => return stopping(&format!("couldn't read any more: {e}")),
        };
        if line.trim().is_empty() {
            continue;
        }
        let mut broke = None;
        respond(&line, &mut session, &mut |message| {
            if broke.is_some() {
                return;
            }
            if let Err(e) = writeln!(stdout, "{message}") {
                broke = Some(e.to_string());
            } else if let Err(e) = stdout.flush() {
                broke = Some(e.to_string());
            }
        });
        if let Some(e) = broke {
            return stopping(&format!("couldn't answer: {e}"));
        }
    }
    stopping("the client closed the connection");
}

/// Why this run is ending, on stderr, which is where an MCP client keeps its log -- Claude
/// Desktop's says as much itself when a server goes away, offering to show anything the server
/// wrote there. This is the only line this program writes anywhere it would be read: stdout
/// carries JSON-RPC and nothing here keeps a log file, so without it a run that ends leaves the
/// client reporting that the server "exited early" and nothing at all to read about why. The
/// distinction it draws is the one that can't be made from outside: a client that has finished
/// with us and a pipe that broke under us both look exactly like a program that stopped.
fn stopping(why: &str) {
    eprintln!("woodsketch-cli mcp: stopping, {why}");
}

/// One message in; out, any progress notifications, then the answer (none for a notification).
#[cfg(test)]
fn handle(line: &str, session: &mut Session) -> Vec<Value> {
    let mut out = Vec::new();
    respond(line, session, &mut |message| out.push(message));
    out
}

/// [`handle`], sending each message as it's ready (progress while a build runs).
pub fn respond(line: &str, session: &mut Session, send: &mut dyn FnMut(Value)) {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return send(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Not JSON" } }));
    };
    let Some(id) = message.get("id").cloned() else { return };
    let method = message["method"].as_str().unwrap_or("");
    let params = &message["params"];
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
            "serverInfo": { "name": "woodsketch", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "WoodSketch designs woodworking projects. Call `guide` first: it explains the project recipe (JSON) that `build` takes (its JSON Schema is the resource woodsketch://recipe-schema). Build, check with `summary`, `movement` and `render`, then change it a piece at a time (`add_part`, `change_part`, `remove`, `add_joint`, `add_profile`, `add_group`; `recipe` shows what it is now), and `save` or write `cut_sheet` / `build_sheets` for the shop."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            // Progress for a client that asked: started, each step of a build, done.
            let token = params["_meta"]["progressToken"].clone();
            let mut progress = |done: usize, total: usize, what: &str| {
                if !token.is_null() {
                    send(
                        json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "progressToken": token, "progress": done, "total": total, "message": what } }),
                    );
                }
            };
            progress(0, 1, "Working");
            let mut last = 1;
            let result = call(params["name"].as_str().unwrap_or(""), &params["arguments"], session, &mut |done, total, what| {
                last = total.max(1);
                progress(done, last, &format!("Building: {what}"));
            });
            progress(last, last, "Done");
            Ok(result)
        }
        "resources/list" => Ok(json!({ "resources": [
            { "uri": "woodsketch://guide", "name": "guide", "title": "How to write a WoodSketch recipe", "mimeType": "text/markdown" },
            { "uri": "woodsketch://recipe-schema", "name": "recipe-schema", "title": "The recipe's JSON Schema", "mimeType": "application/schema+json" },
            { "uri": "woodsketch://recipe", "name": "recipe", "title": "The current drawing's recipe", "mimeType": "application/json" }
        ] })),
        "resources/read" => match params["uri"].as_str().unwrap_or("") {
            uri @ "woodsketch://guide" => Ok(json!({ "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": crate::GUIDE }] })),
            uri @ "woodsketch://recipe-schema" => {
                Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/schema+json", "text": recipe::schema().to_string() }] }))
            }
            uri @ "woodsketch://recipe" => match &session.recipe {
                Some(r) => {
                    Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(r).unwrap_or_default() }] }))
                }
                None => Err(json!({ "code": -32002, "message": "No drawing yet: build one from a recipe, or open a file." })),
            },
            other => Err(json!({ "code": -32002, "message": format!("No resource {other}") })),
        },
        "prompts/list" => Ok(json!({ "prompts": [{
            "name": "design",
            "title": "Design a woodworking project",
            "description": "Design a piece of furniture in WoodSketch: a recipe built, checked and refined, then the shop sheets.",
            "arguments": [
                { "name": "project", "description": "What to make, like \"a cherry nightstand with one drawer\"", "required": true },
                { "name": "size", "description": "Overall size, if it matters (\"24 x 16 x 26 inches\")", "required": false }
            ]
        }] })),
        "prompts/get" => {
            let project = params["arguments"]["project"].as_str().unwrap_or("a small bookcase");
            let size = params["arguments"]["size"].as_str().map(|s| format!(" about {s}")).unwrap_or_default();
            Ok(json!({ "description": "Design a woodworking project", "messages": [{ "role": "user", "content": { "type": "text", "text": format!(
                "Design {project}{size} with WoodSketch. Read the `guide` tool first. Build it as a recipe with real joinery (dados, mortise and tenons, dovetails where they suit), check it with `summary`, `movement` and `render`, fix any problems or wood movement warnings, then change it piece by piece until it's right. Finish by writing the cut sheet and build sheets, and tell me what to buy."
            ) } }] }))
        }
        other => Err(json!({ "code": -32601, "message": format!("No method {other}") })),
    };
    send(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    });
}

/// What a tool does to the drawing, which is what a client needs to know before it offers to
/// run one unasked. A name and a sentence of prose leave no way to tell `render` from `remove`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Changes {
    /// Answers a question and leaves everything as it was.
    Nothing,
    /// Adds to the drawing, or writes the file the caller named. Nothing already in the drawing
    /// is replaced or taken away, so there is nothing here to undo by hand.
    Adds,
    /// Replaces or takes away what is in the drawing: a rebuild from a recipe, a part removed, a
    /// part's size changed. These are what a client should ask about.
    Takes,
}

impl Changes {
    /// As MCP writes them. `readOnlyHint` and `destructiveHint` are what the directory's review
    /// asks for; `openWorldHint` is false for all twenty-one because nothing here reaches a network.
    fn hints(self) -> Value {
        json!({
            "readOnlyHint": self == Changes::Nothing,
            "destructiveHint": self == Changes::Takes,
            "openWorldHint": false,
        })
    }
}

/// The title and the hints as one object, since `json!` has no way to spread one into another.
fn annotations(title: &str, changes: Changes) -> Value {
    let mut out = changes.hints();
    out["title"] = json!(title);
    out
}

fn tool(name: &str, title: &str, changes: Changes, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "annotations": annotations(title, changes),
        "inputSchema": { "type": "object", "properties": properties, "required": required }
    })
}

fn tools() -> Vec<Value> {
    let path = json!({ "type": "string", "description": "A file path" });
    let name = json!({ "type": "string", "description": "A part's name (or a copy's, template's or group's)" });
    vec![
        tool("guide", "Recipe guide", Changes::Nothing, "How to write a WoodSketch project recipe, with an example. Read this before build.", json!({}), &[]),
        tool(
            "build",
            "Build from a recipe",
            Changes::Takes,
            "Build the drawing from a project recipe (see guide). Replaces the current drawing, so it is no longer saved to the file the last one was: `save` after building to keep it, and to have the WoodSketch app follow the changes that come after. Returns a summary (size, parts by material, joints, wood movement) or every problem found, each naming the recipe item to fix.",
            json!({ "recipe": { "type": "object", "description": "The project recipe (JSON object, or a string of JSON)" } }),
            &["recipe"],
        ),
        tool(
            "recipe",
            "Read the drawing as a recipe",
            Changes::Adds,
            "The current drawing as a recipe (built from one, or read back from a file opened), with notes on anything a recipe can't say. Give \"to\" to write it to a file instead, which is the only way to get the recipe of a drawing too big to say in an answer.",
            json!({ "to": { "type": "string", "description": "Optional: a .json path to write the recipe to, instead of answering with it" } }),
            &[],
        ),
        tool(
            "add_part",
            "Add a part",
            Changes::Adds,
            "Add a part to the drawing (a board as a box, as in the recipe's parts) and rebuild.",
            json!({ "part": recipe::item_schema::<PartSpec>() }),
            &["part"],
        ),
        tool(
            "change_part",
            "Change a part",
            Changes::Takes,
            "Change some of a part's fields (like {\"at\": [0, 0, 12]} or {\"size\": [30, 10, 0.75]}; a new name is followed by its joints) and rebuild.",
            json!({ "name": name, "changes": { "type": "object" } }),
            &["name", "changes"],
        ),
        tool(
            "change_stock",
            "Change the sizes a material is sold in",
            Changes::Takes,
            "Say what sizes a material is sold in where the person buys it (like {\"thicknesses\": [\"12mm\", \"18mm\"], \"sheets\": [[\"2440mm\", \"1220mm\"]]}), for the cut list to pick from, and rebuild. Materials start with US sizes. Only the lists given change.",
            json!({ "material": { "type": "string", "description": "A material's id or name" }, "stock": recipe::item_schema::<StockSpec>() }),
            &["material", "stock"],
        ),
        tool(
            "remove",
            "Remove a part, template or group",
            Changes::Takes,
            "Take out a part (with its copies), template or group, and the joints and profiles on it, and rebuild.",
            json!({ "name": name }),
            &["name"],
        ),
        tool(
            "add_joint",
            "Add a joint",
            Changes::Adds,
            "Add a joint between two parts (as in the recipe's joints) and rebuild.",
            json!({ "joint": recipe::item_schema::<JointSpec>() }),
            &["joint"],
        ),
        tool(
            "remove_joint",
            "Remove a joint",
            Changes::Takes,
            "Take out the joints of `part` into `into` (of one `kind`, or all) and rebuild.",
            json!({ "part": name, "into": name, "kind": { "type": "string" } }),
            &["part", "into"],
        ),
        tool(
            "add_profile",
            "Add an edge profile",
            Changes::Adds,
            "Add an edge profile to a part (as in the recipe's profiles) and rebuild.",
            json!({ "profile": recipe::item_schema::<ProfileSpec>() }),
            &["profile"],
        ),
        tool(
            "add_group",
            "Group parts",
            Changes::Adds,
            "Put parts already in the drawing into a group (or a component), so a drawer or a door is one thing to move, turn and count. Takes the parts' names; `remove` takes a group out again, leaving its parts.",
            json!({ "group": recipe::item_schema::<GroupSpec>() }),
            &["group"],
        ),
        tool(
            "open",
            "Open a drawing",
            Changes::Takes,
            "Open a .woodsketch drawing, a recipe .json, or a SketchUp 2021+ .skp as the current drawing (read back as a recipe to change). A drawing whose read-back lost something, or that is too big to rebuild in reasonable time, opens for reading but refuses edits, saying why; \"anyway\": true opens it for editing regardless.",
            json!({ "path": path, "anyway": { "type": "boolean", "description": "Edit it even though rebuilding it would lose something or take very long" } }),
            &["path"],
        ),
        tool(
            "save",
            "Save the drawing",
            Changes::Adds,
            "Save the current drawing as a .woodsketch file (the WoodSketch app opens it).",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "summary",
            "Summarize the drawing",
            Changes::Nothing,
            "The current drawing's overall size, parts by material with sizes, joints and wood movement warnings.",
            json!({}),
            &[],
        ),
        tool(
            "select",
            "Find parts by tag or material",
            Changes::Nothing,
            "Which groups and components carry a tag or are painted with a material, by the names the other tools take: the whole drawing, at any depth. With neither, everything in it. \"Untagged\" and \"Default\" are the words for carrying no tag and wearing no paint, which is how to find what was missed.",
            json!({
                "tag": { "type": "string", "description": "A tag's name or Folder / Tag path (a folder means every tag in it), or \"Untagged\"" },
                "material": { "type": "string", "description": "A material's name, or \"Default\" for unpainted" },
                "invert": { "type": "boolean", "description": "Everything that doesn't match instead" }
            }),
            &[],
        ),
        tool(
            "cut_list",
            "Cut list",
            Changes::Nothing,
            "The current drawing's cut list: each material's parts (label, name, count, length x width x thickness), and hardware.",
            json!({ "format": { "type": "string", "enum": ["text", "csv"] } }),
            &[],
        ),
        tool(
            "movement",
            "Wood movement check",
            Changes::Nothing,
            "The wood movement check: how much each solid-wood part moves across its grain, and where parts fight it.",
            json!({}),
            &[],
        ),
        tool(
            "render",
            "Render a picture",
            Changes::Nothing,
            "A picture of the current drawing (PNG), zoomed to fit: from a standard view or any angle, light or dark, parts picked out.",
            json!({
                "view": { "type": "string", "enum": ["iso", "top", "front", "right"] },
                "angle": { "type": "array", "items": { "type": "number" }, "description": "[around, up] in degrees: around from the front toward the right, up from level" },
                "dark": { "type": "boolean" },
                "highlight": { "type": "array", "items": { "type": "string" }, "description": "Parts or groups to pick out, by name (inside groups too)" },
                "width": { "type": "integer" },
                "height": { "type": "integer" }
            }),
            &[],
        ),
        tool(
            "cut_sheet",
            "Write the cut sheet",
            Changes::Adds,
            "Write the printable cut sheet (parts, what to buy, cutting diagrams) as an HTML file.",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "build_sheets",
            "Write the build sheets",
            Changes::Adds,
            "Write the build sheets (a page per part with its steps, then assembly) as an HTML file.",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "export",
            "Export the geometry",
            Changes::Adds,
            "Export the current drawing as .obj (with .mtl) or .stl for other 3D programs, or as .dxf or .svg: each part flattened for CNC (its outline, through holes, and pockets on layers by depth; what a router can't cut from a face is listed, not drawn).",
            json!({ "path": path, "millimeters": { "type": "boolean" } }),
            &["path"],
        ),
    ]
}

/// Text content, marked as an error or not.
/// The most a tool will say in one answer. A recipe past this goes to a file: the Small house,
/// the biggest thing shipped with the app, is 91 KB, so this is ten times anything a person
/// designs and a four-hundredth of the import that found the problem.
const MOST_TO_SAY: usize = 1024 * 1024;

fn text(text: impl Into<String>, error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }], "isError": error })
}

/// A recipe item from the arguments: an object, or a string of JSON.
fn item<T: serde::de::DeserializeOwned>(value: &Value, what: &str) -> Result<T, String> {
    let value = match value {
        Value::String(s) => serde_json::from_str(s).map_err(|e| format!("The {what} isn't JSON: {e}"))?,
        Value::Null => return Err(format!("Give a \"{what}\".")),
        other => other.clone(),
    };
    serde_json::from_value(value).map_err(|e| format!("The {what} doesn't fit the recipe format: {e}"))
}

fn call(name: &str, args: &Value, session: &mut Session, progress: &mut dyn FnMut(usize, usize, &str)) -> Value {
    let path = || args["path"].as_str().map(Path::new).ok_or("Give a \"path\".".to_owned());
    let result: Result<Value, String> = (|| {
        // Edits: change the recipe and rebuild, or leave both as they were.
        let mut edit = |change: &dyn Fn(&mut Recipe) -> Result<String, String>| -> Result<Value, String> {
            let mut recipe = session.recipe.clone().ok_or("No drawing yet: build one from a recipe, or open a file.")?;
            // Refused before anything is rebuilt or written, because both halves of an edit are
            // the harm: the rebuild takes the time, and the save puts the result over the
            // original.
            if let Some(why) = &session.refuse_edits {
                return Err(why.clone());
            }
            // Checked before anything changes: an edit that would write over someone else's work
            // is refused whole, leaving this session and the file as they were. The drawing
            // follows its file in both directions, so this is the other side of that.
            if let Some(theirs) = changed_underneath(session) {
                return Err(theirs);
            }
            let said = change(&mut recipe)?;
            let mut doc = recipe::build_reporting(&recipe, &mut *progress)
                .map_err(|errors| format!("That doesn't build, so nothing changed:\n- {}", errors.join("\n- ")))?;
            // The view the drawing is looked at from is not in the recipe -- it is where somebody
            // has their window pointed, not part of the design -- so a rebuild starts without one
            // and the save below would write it away. Nobody would see it go: the app keeps the
            // camera it has through a reload, so the loss only shows the next time the drawing is
            // opened. Carry it across instead.
            if let Some(camera) = session.drawing.as_ref().and_then(Document::camera).cloned() {
                doc.set_camera(camera);
            }
            // The drawing's axes go the same way, and for the same reason: where somebody has
            // pointed red is theirs, a recipe says nothing about it, and a rebuild would quietly
            // put it back to the world's.
            if let Some(axes) = session.drawing.as_ref().map(Document::axes) {
                doc.set_axes(axes);
            }
            // And whether guides, dimensions and text are put away (View > Guides and its two
            // neighbours). Those are saved with the drawing and a recipe says nothing about them
            // either, so a rebuild would show somebody every mark they had just hidden. Carrying
            // them is also why they are no part of `roundtrip::Facts`: an edit doesn't lose them,
            // so measuring them would refuse an edit that is fine.
            if let Some(theirs) = session.drawing.as_ref().map(Document::scene) {
                // A read-back recipe is always in inches. Keep the drawing's own units
                // without an undo snapshot or changing the units the session answers in.
                doc.restore_units(theirs.units);
                let (guides, dimensions, text) = (theirs.guides_hidden, theirs.dimensions_hidden, theirs.text_hidden);
                doc.set_guides_hidden(guides);
                doc.set_dimensions_hidden(dimensions);
                doc.set_text_hidden(text);
            }
            let summary = recipe::summary(&doc);
            (session.drawing, session.recipe) = (Some(doc), Some(recipe));
            // Write it back to its file, so the app beside you shows the change. Nothing to
            // write to until `open` or `save` has named one.
            let saved = match session.path.clone() {
                Some(path) => match save_remembering(session, &path) {
                    Ok(()) => String::new(),
                    // The edit itself worked, so say the file didn't take it rather than fail.
                    Err(e) => format!("\n(Changed here, but couldn't be saved: {e})"),
                },
                None => String::new(),
            };
            Ok(text(format!("{said}\n{summary}{saved}"), false))
        };
        match name {
            "add_part" => {
                let part: PartSpec = item(&args["part"], "part")?;
                return edit(&|r| r.add_part(part.clone(), false).map(|()| format!("Added {}.", part.name)));
            }
            "change_part" => {
                let who = args["name"].as_str().ok_or("Give the part's \"name\".")?.to_owned();
                let changes = args["changes"].clone();
                return edit(&|r| r.change_part(&who, &changes).map(|()| format!("Changed {who}.")));
            }
            "change_stock" => {
                let material = args["material"].as_str().ok_or("Give the \"material\".")?.to_owned();
                let stock: StockSpec = item(&args["stock"], "stock")?;
                return edit(&|r| r.change_stock(&material, &stock).map(|()| format!("Changed the sizes {material} is sold in.")));
            }
            "remove" => {
                let who = args["name"].as_str().ok_or("Give the \"name\" to take out.")?.to_owned();
                return edit(&|r| r.remove(&who).map(|()| format!("Took out {who}.")));
            }
            "add_joint" => {
                let joint: JointSpec = item(&args["joint"], "joint")?;
                return edit(&|r| {
                    r.joints.push(joint.clone());
                    Ok(format!("Added a {} of {} into {}.", joint.kind, joint.part, joint.into))
                });
            }
            "remove_joint" => {
                let (part, into) = (args["part"].as_str().ok_or("Give the \"part\".")?.to_owned(), args["into"].as_str().ok_or("Give \"into\".")?.to_owned());
                let kind = args["kind"].as_str().map(str::to_owned);
                return edit(&|r| r.remove_joint(&part, &into, kind.as_deref()).map(|n| format!("Took out {n} joint(s).")));
            }
            "add_profile" => {
                let profile: ProfileSpec = item(&args["profile"], "profile")?;
                return edit(&|r| {
                    r.profiles.push(profile.clone());
                    Ok(format!("Added a {} on {}.", profile.profile, profile.part))
                });
            }
            "add_group" => {
                let group: GroupSpec = item(&args["group"], "group")?;
                return edit(&|r| {
                    let what = if group.component { "component" } else { "group" };
                    let count = group.parts.len();
                    r.add_group(group.clone()).map(|()| format!("Grouped {count} part(s) into the {what} {}.", group.name))
                });
            }
            _ => {}
        }
        let current = || session.drawing.as_ref().ok_or("No drawing yet: build one from a recipe, or open a file.".to_owned());
        match name {
            "guide" => Ok(text(crate::GUIDE, false)),
            "build" => {
                let json = match &args["recipe"] {
                    Value::String(s) => s.clone(),
                    Value::Null => return Err("Give a \"recipe\".".into()),
                    other => other.to_string(),
                };
                let mut parsed = recipe::parse(&json)?;
                let doc = recipe::build_reporting(&parsed, &mut *progress).map_err(|errors| {
                    format!(
                        "The recipe has {} problem(s):
- {}",
                        errors.len(),
                        errors.join(
                            "
- "
                        )
                    )
                })?;
                let summary = recipe::summary(&doc);
                woodsketch_doc::recipe_of::include_built_materials(&mut parsed, &doc);
                (session.drawing, session.recipe) = (Some(doc), Some(parsed));
                // Built from a recipe, so the recipe is the drawing and rebuilding it loses
                // nothing: whatever the drawing put away before, this one can be edited.
                session.refuse_edits = None;
                // A different drawing now, so any file the session was writing to is no longer
                // its own: `save` names one again, rather than this quietly overwriting it.
                // Say so: a build that quietly stops the app following along looks like the
                // drawing has frozen, and the person has to ask why nothing is happening.
                let dropped = session.path.take();
                session.written = None;
                let note = match dropped {
                    Some(path) => format!(
                        "\nThis is a new drawing, so it is no longer saved to {}. `save` it (there or somewhere else) to keep it and to have the WoodSketch app follow your changes again.",
                        path.display()
                    ),
                    None => String::new(),
                };
                Ok(text(format!("Built.\n{summary}{note}"), false))
            }
            "recipe" => {
                let recipe = session.recipe.as_ref().ok_or("No drawing yet: build one from a recipe, or open a file.")?;
                let written = serde_json::to_string_pretty(recipe).map_err(|e| e.to_string())?;
                // A recipe read back from an imported model can be hundreds of megabytes, and
                // answering with it takes the server down with the message: it is held in a
                // string, escaped into a JSON-RPC envelope, and sent to a client that has to
                // hold it too. Write it to a file instead, which is also the only shape anyone
                // can do anything with at that size.
                match args["to"].as_str() {
                    Some(to) => {
                        std::fs::write(to, &written).map_err(|e| format!("Couldn't write {to}: {e}"))?;
                        Ok(text(format!("Wrote the recipe to {to} ({} KB).", written.len() / 1024), false))
                    }
                    None if written.len() > MOST_TO_SAY => Err(format!(
                        "This drawing's recipe is {} MB laid out to read, which is more than this answer can carry. Call `recipe` again with \"to\": \"<a path>.json\" to write it to a file, or use `summary` for what it is made of.",
                        written.len() / (1024 * 1024)
                    )),
                    None => Ok(text(written, false)),
                }
            }
            "open" => {
                let opened = path()?;
                let anyway = args["anyway"].as_bool().unwrap_or(false);
                let doc = crate::load(opened)?;
                let summary = recipe::summary(&doc);
                let (read, notes) = woodsketch_doc::recipe_of::from_document(&doc);
                // Build the recipe and measure what comes out, rather than trusting the notes to
                // name everything a read-back can lose: they twice didn't. Costs about what one
                // edit costs, which is a second on the largest drawing here.
                let differences = woodsketch_doc::roundtrip::differences(&doc, &read);
                let refusal = if anyway { None } else { why_not_edit(&notes, &differences) };
                let warning = match &refusal {
                    Some(why) => format!("\n\nThis drawing can be looked at here but not edited. {why}"),
                    None => String::new(),
                };
                session.refuse_edits = refusal;
                // Said even when "anyway" was asked for: whoever opens it regardless should still
                // read what they are giving up.
                let told: Vec<&str> = notes.iter().chain(&differences).map(String::as_str).collect();
                let notes = if told.is_empty() { String::new() } else { format!("\nRead back as a recipe and built again, but:\n- {}", told.join("\n- ")) };
                (session.drawing, session.recipe) = (Some(doc), Some(read));
                // Only a WoodSketch drawing becomes the file this session writes to. A SketchUp
                // model or a recipe is a source, not a destination.
                let following = if is_drawing(opened) {
                    session.path = Some(opened.to_owned());
                    session.written = std::fs::read_to_string(opened).ok();
                    "\nChanges from here on are saved to it as they're made, so the WoodSketch app will show them as you work."
                } else {
                    session.path = None;
                    session.written = None;
                    "\nThis isn't a WoodSketch drawing, so it won't be written to: `save` the drawing somewhere to keep it (and to have the app follow your changes)."
                };
                Ok(text(format!("Opened.\n{summary}{notes}{following}{warning}"), false))
            }
            "save" => {
                let to = path()?;
                let first = session.path.as_deref() != Some(to);
                // Asking to save is saying where the drawing belongs, so this writes even when
                // the file changed underneath: it's the deliberate way to overwrite, and the
                // only one. `written` is taken from what goes out, so edits can follow again.
                let overwrote = !first && changed_underneath(session).is_some();
                session.path = Some(to.to_owned());
                save_remembering(session, to)?;
                // Worth saying once, so an assistant can pass it on to whoever it's working for.
                let following =
                    if first { " Changes from here on are saved to it as they're made, so the WoodSketch app will show them as you work." } else { "" };
                let over = if overwrote { " This replaced changes something else had made to that file." } else { "" };
                Ok(text(format!("Saved {}.{following}{over}", to.display()), false))
            }
            "summary" => Ok(text(recipe::summary(current()?), false)),
            "select" => {
                Ok(text(crate::select_text(current()?, args["tag"].as_str(), args["material"].as_str(), args["invert"].as_bool().unwrap_or(false)), false))
            }
            "cut_list" => {
                let doc = current()?;
                let list = cutlist::cut_list(doc.scene());
                Ok(text(if args["format"].as_str() == Some("csv") { cutlist::to_csv(&list) } else { crate::cut_list_text(&list, doc.scene()) }, false))
            }
            "movement" => Ok(text(crate::movement_text(current()?), false)),
            "render" => {
                let doc = current()?;
                let angle = match args["angle"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<_>>()) {
                    Some(a) if a.len() == 2 => Some((a[0] as f32, a[1] as f32)),
                    Some(_) => return Err("An angle is [around, up] in degrees.".into()),
                    None => None,
                };
                let options = crate::picture::Options {
                    view: crate::picture::view(args["view"].as_str().unwrap_or("iso"))?,
                    angle,
                    size: [args["width"].as_u64().unwrap_or(1000).clamp(64, 4096) as u32, args["height"].as_u64().unwrap_or(700).clamp(64, 4096) as u32],
                    dark: args["dark"].as_bool().unwrap_or(false),
                    highlight: args["highlight"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
                    ..Default::default()
                };
                let png = crate::picture::render(doc, &options)?;
                Ok(json!({ "content": [{ "type": "image", "data": base64(&png), "mimeType": "image/png" }], "isError": false }))
            }
            "cut_sheet" => {
                let to = path()?;
                std::fs::write(to, crate::cut_sheet(current()?)).map_err(|e| e.to_string())?;
                Ok(text(format!("Wrote {}.", to.display()), false))
            }
            "build_sheets" => {
                let to = path()?;
                let doc = current()?;
                let list = cutlist::cut_list(doc.scene());
                std::fs::write(to, woodsketch_doc::buildsheet::to_html(doc.scene(), &list, "Build sheets")).map_err(|e| e.to_string())?;
                Ok(text(format!("Wrote {}.", to.display()), false))
            }
            "export" => {
                let to = path()?;
                crate::export_to(current()?, to, args["millimeters"].as_bool().unwrap_or(false))?;
                Ok(text(format!("Wrote {}.", to.display()), false))
            }
            other => Err(format!("No tool \"{other}\".")),
        }
    })();
    result.unwrap_or_else(|e| text(e, true))
}

/// Standard base64, for image content.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> shift & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer to a request (the last message out).
    fn ask(session: &mut Session, message: Value) -> Value {
        handle(&message.to_string(), session).pop().expect("an answer")
    }

    /// Every tool says what it is and whether it changes anything. A name and a sentence of
    /// prose leave a client no way to tell `render` from `remove`, and the whole list is checked
    /// rather than one of them, so a tool added without being classified fails here.
    #[test]
    fn every_tool_says_what_it_is_and_whether_it_changes_anything() {
        // Written out rather than read off the tools, so that moving one between these lists is a
        // decision somebody makes on purpose and not a diff that passes itself.
        let answers_only = ["guide", "summary", "select", "cut_list", "movement", "render"];
        let takes_away = ["build", "open", "change_part", "change_stock", "remove", "remove_joint"];
        let tools = tools();
        assert_eq!(tools.len(), 21, "the count is here so a new tool reaches this test");
        for t in &tools {
            let name = t["name"].as_str().expect("a name");
            let hints = &t["annotations"];
            let title = t["title"].as_str().unwrap_or_default();
            assert!(!title.is_empty(), "{name} has no title");
            assert_eq!(hints["title"].as_str(), Some(title), "{name}: the two titles disagree");
            assert!(name.len() <= 64, "{name} is longer than MCP allows");
            let read_only = hints["readOnlyHint"].as_bool().expect("a readOnlyHint");
            let destructive = hints["destructiveHint"].as_bool().expect("a destructiveHint");
            assert_eq!(read_only, answers_only.contains(&name), "{name}: readOnlyHint disagrees with the list above");
            assert_eq!(destructive, takes_away.contains(&name), "{name}: destructiveHint disagrees with the list above");
            assert!(!(read_only && destructive), "{name} cannot be both");
            assert_eq!(hints["openWorldHint"].as_bool(), Some(false), "{name}: nothing here reaches a network");
            // The thing the hints exist for: a tool that edits the drawing is never read-only.
            let edits = name.starts_with("add_") || name.starts_with("remove") || name.starts_with("change_") || matches!(name, "build" | "open" | "save");
            assert!(!(edits && read_only), "{name} edits the drawing and calls itself read-only");
        }
    }

    fn call_tool(session: &mut Session, id: u32, name: &str, arguments: Value) -> Value {
        ask(session, json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }))["result"].clone()
    }

    fn said(result: &Value) -> &str {
        result["content"][0]["text"].as_str().unwrap_or("")
    }

    /// A drawing that can't be written as a recipe without losing something must not be edited
    /// through one. The edit path rebuilds from the recipe and saves the result over the
    /// original in a single call, so what the read-back dropped would leave the file with it --
    /// which is what happened to an imported drawing that came back four times the size and
    /// A drawing that can't be written as a recipe whole opens to read and refuses edits,
    /// because every edit rebuilds it from that recipe and saves the result over the original:
    /// what the recipe couldn't say would be gone from the file, which is what happened to an
    /// imported drawing that came back 8 5/8" shorter.
    #[test]
    fn a_drawing_whose_recipe_loses_something_opens_to_read_but_not_to_edit() {
        // A reference image: a photo is not text, so no recipe can carry one. (A flat figure
        // used to stand here and no longer does -- those are carried now.)
        const PNG: [u8; 69] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
            0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x68, 0x70, 0x50, 0x00,
            0x00, 0x02, 0x24, 0x00, 0xe1, 0xab, 0x59, 0x62, 0x27, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let mut doc = woodsketch_doc::Document::default();
        doc.add_board(
            &woodsketch_doc::board::Board {
                origin: glam::DVec3::ZERO,
                length_dir: glam::DVec3::X,
                width_dir: glam::DVec3::Y,
                length: 30.0,
                width: 11.25,
                thickness: 0.75,
            },
            None,
        )
        .expect("a board");
        doc.add_reference_image(PNG.to_vec(), "Plan", 24.0).expect("a reference image");

        let dir = std::env::temp_dir().join("woodsketch-lossy-test");
        std::fs::create_dir_all(&dir).expect("a place to write");
        let path = dir.join("lossy.woodsketch");
        std::fs::write(&path, woodsketch_doc::file::to_string(doc.scene())).expect("written");

        // The read-back loses the picture, so editing is refused -- and the refusal says what
        // would be lost rather than only that something would.
        let mut session = Session::default();
        let opened = call_tool(&mut session, 1, "open", json!({ "path": path.to_string_lossy() }));
        let told = said(&opened).to_owned();
        assert!(told.contains("not edited"), "{told}");
        assert!(told.contains("reference image"), "it names what would go: {told}");
        let refused = call_tool(&mut session, 2, "change_part", json!({ "name": "Group#1", "changes": { "size": [30, 10, 0.75] } }));
        assert_eq!(refused["isError"], true, "{refused}");
        assert!(said(&refused).contains("reference image"), "{}", said(&refused));

        // Saying so out loud opens it for editing anyway.
        let again = call_tool(&mut session, 3, "open", json!({ "path": path.to_string_lossy(), "anyway": true }));
        assert!(!said(&again).contains("not edited"), "{}", said(&again));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The measurement is a guard in its own right, not a second opinion on the notes. Paint on
    /// single faces is the case it was written for -- it read back with nothing to say, because a
    /// recipe part carried one material and so had nowhere for that paint to be, and the drawing
    /// came back white. A recipe carries it now, and what is left is the part a recipe describes
    /// by its *profile* rather than by its faces: there the faces are the build's to cut, so
    /// their paint has nowhere to go. `open` builds the recipe and measures what comes out, and
    /// refuses on what it finds.
    #[test]
    fn a_difference_the_recipe_cant_carry_is_measured_and_refused() {
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-measured-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a place to write");
        let path = dir.join("painted.woodsketch");

        let mut doc = woodsketch_doc::Document::default();
        let board = doc
            .add_board(
                &woodsketch_doc::board::Board {
                    origin: glam::DVec3::ZERO,
                    length_dir: glam::DVec3::X,
                    width_dir: glam::DVec3::Y,
                    length: 30.0,
                    width: 11.25,
                    thickness: 0.75,
                },
                None,
            )
            .expect("a board");
        // A roundover run along its top edges, so the recipe says the profile and the build cuts
        // the faces again.
        assert!(
            doc.profile_edges(
                board,
                woodsketch_doc::profile::Profile::Roundover,
                0.25,
                woodsketch_doc::profile::Edges::AroundFace { axis: 2, positive: true, sides: [true, true, true, true] },
            )
            .is_ok(),
            "profiled"
        );
        let walnut =
            doc.edit_scene(|scene, _| scene.add_material(woodsketch_doc::Material::new("Walnut", [90, 60, 40], woodsketch_doc::MaterialKind::SolidWood, true)));
        assert!(doc.enter(board));
        let face = doc.container().model.faces().next().expect("a face").0;
        assert_eq!(doc.paint(&[woodsketch_doc::Entity::Face(face)], Some(walnut)), 1);
        doc.exit();
        woodsketch_doc::file::save(doc.scene(), &path).unwrap();

        let mut session = Session::default();
        let opened = call_tool(&mut session, 1, "open", json!({ "path": path.to_string_lossy() }));
        let told = said(&opened).to_owned();
        assert!(told.contains("not edited"), "{told}");
        assert!(told.contains("painted on its own and comes back bare"), "it says what the measurement found: {told}");
        let refused = call_tool(&mut session, 2, "change_part", json!({ "name": "Board", "changes": { "size": [30, 10, 0.75] } }));
        assert_eq!(refused["isError"], true, "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The recipe of an imported drawing can be hundreds of megabytes, which no answer can
    /// carry: asking for it took the server down. It goes to a file instead.
    #[test]
    fn a_recipe_can_be_written_to_a_file_instead_of_said() {
        let mut session = Session::default();
        let recipe = json!({
            "materials": [{ "id": "walnut", "library": "Walnut" }],
            "parts": [{ "name": "Side", "material": "walnut", "size": [30, 11.25, 0.75], "at": [0, 0, 0] }]
        });
        assert_eq!(call_tool(&mut session, 1, "build", json!({ "recipe": recipe }))["isError"], false);
        let dir = std::env::temp_dir().join("woodsketch-recipe-to-file-test");
        std::fs::create_dir_all(&dir).expect("a place to write");
        let to = dir.join("out.json");
        let wrote = call_tool(&mut session, 2, "recipe", json!({ "to": to.to_string_lossy() }));
        assert_eq!(wrote["isError"], false, "{wrote}");
        assert!(said(&wrote).contains("Wrote the recipe to"), "{}", said(&wrote));
        let written = std::fs::read_to_string(&to).expect("it is there");
        assert!(written.contains("\"Side\""), "and it is the recipe");
        // Small enough to say, so asking without a path still answers with it.
        let said_out = said(&call_tool(&mut session, 3, "recipe", json!({}))).to_owned();
        assert!(said_out.contains("\"Side\""), "{said_out}");
        assert!(said_out.len() < MOST_TO_SAY, "a drawing of one board is nowhere near the limit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent has no selection to make, so "select all the walnut" is a question answered with
    /// names -- the names its other tools take. The whole drawing, at any depth, since there is
    /// no container open to scope it to.
    #[test]
    fn an_agent_asks_what_carries_a_tag_and_what_is_painted_with_a_material() {
        let mut session = Session::default();
        let recipe = json!({
            "materials": [{ "id": "walnut", "library": "Walnut" }, { "id": "ply", "library": "Baltic Birch Plywood" }],
            "tags": [{ "name": "Carcass" }, { "name": "Shelves" }],
            "parts": [
                { "name": "Side", "material": "walnut", "size": [30, 11.25, 0.75], "at": [0, 0, 0], "copies": [{ "name": "Side 2", "at": [20, 0, 0] }], "tag": "Carcass" },
                { "name": "Shelf", "material": "walnut", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12], "tag": "Shelves" },
                { "name": "Back", "material": "ply", "size": [20, 30, 0.25], "at": [0.75, 11, 0], "tag": "Carcass" }
            ]
        });
        let built = call_tool(&mut session, 1, "build", json!({ "recipe": recipe }));
        assert_eq!(built["isError"], false, "{built}");

        let walnut = said(&call_tool(&mut session, 2, "select", json!({ "material": "Walnut" }))).to_owned();
        assert!(walnut.contains("Side x2"), "both copies counted: {walnut}");
        assert!(walnut.contains("Shelf"), "{walnut}");
        assert!(!walnut.contains("Back"), "the plywood one is not walnut: {walnut}");
        assert!(walnut.contains("3 of 4"), "{walnut}");

        let carcass = said(&call_tool(&mut session, 3, "select", json!({ "tag": "carcass" }))).to_owned();
        assert!(carcass.contains("Side x2") && carcass.contains("Back"), "case ignored: {carcass}");
        assert!(!carcass.contains("Shelf"), "{carcass}");

        // Both at once, and everything else.
        let both = said(&call_tool(&mut session, 4, "select", json!({ "tag": "Carcass", "material": "Walnut" }))).to_owned();
        assert!(both.contains("Side x2") && !both.contains("Back"), "{both}");
        let rest = said(&call_tool(&mut session, 5, "select", json!({ "material": "Walnut", "invert": true }))).to_owned();
        assert!(rest.contains("Back") && !rest.contains("Side"), "{rest}");

        // Nothing matching says so rather than answering with an empty list.
        let none = said(&call_tool(&mut session, 6, "select", json!({ "material": "Teak" }))).to_owned();
        assert!(none.contains("Nothing matches"), "{none}");
    }

    #[test]
    fn tool_schemas_include_their_field_types() {
        let list = ask(&mut Session::default(), json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        let tools = list["result"]["tools"].as_array().unwrap();
        for tool in tools {
            assert!(!tool["inputSchema"].to_string().contains("\"$ref\""), "expected inline field types in {}", tool["name"]);
        }
        let change = tools.iter().find(|tool| tool["name"] == "change_stock").unwrap();
        let stock = &change["inputSchema"]["properties"]["stock"];
        assert_eq!(stock["additionalProperties"], false);
        let thicknesses = stock["properties"]["thicknesses"].to_string();
        assert!(thicknesses.contains("\"number\"") && thicknesses.contains("\"string\""), "{thicknesses}");
    }

    #[test]
    fn an_agent_initializes_lists_tools_and_builds_a_drawing() {
        let mut session = Session::default();
        let init = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }));
        assert_eq!(init["result"]["serverInfo"]["name"], "woodsketch");
        assert!(
            handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(), &mut session).is_empty(),
            "no answer to a notification"
        );
        let list = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"build") && names.contains(&"render") && names.contains(&"guide") && names.contains(&"change_part"), "{names:?}");

        assert!(said(&call_tool(&mut session, 3, "guide", json!({}))).contains("\"parts\""));

        let recipe = json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "at": [0, 0, 0], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12] }
            ],
            "joints": [{ "kind": "let_in", "part": "Shelf", "into": "Side" }]
        });
        let built = call_tool(&mut session, 4, "build", json!({ "recipe": recipe }));
        assert_eq!(built["isError"], false, "{built}");
        assert!(said(&built).contains("Red Oak"));
        assert!(said(&call_tool(&mut session, 5, "cut_list", json!({ "format": "csv" }))).contains("Shelf"));

        // A mistake comes back as a tool error naming the item.
        let bad = call_tool(&mut session, 6, "build", json!({ "recipe": { "parts": [{ "name": "Shelf", "size": [20, 10, 0.75], "material": "teak" }] } }));
        assert_eq!(bad["isError"], true);
        assert!(said(&bad).contains("parts[0] (Shelf): no material \"teak\""));
        let unknown = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 7, "method": "nothing/here" }));
        assert_eq!(unknown["error"]["code"], -32601);
    }

    /// The first material's id in the session's recipe. Reading a drawing back names materials
    /// after themselves, so an id from the recipe that built it may no longer be the one to use.
    fn first_material(session: &Session) -> String {
        session.recipe.as_ref().and_then(|r| r.materials.first()).map(|m| m.id.clone()).expect("a material")
    }

    #[test]
    fn an_edit_wont_write_over_changes_made_in_the_app() {
        // The other side of #6: the app no longer loses the assistant's work, and the assistant
        // mustn't lose the person's. A hand edit saved in WoodSketch is not overwritten silently.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-theirs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hutch.woodsketch");

        let mut session = Session::default();
        call_tool(
            &mut session,
            1,
            "build",
            json!({ "recipe": {
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [{ "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "length": "z" }],
        } }),
        );
        call_tool(&mut session, 2, "save", json!({ "path": path.to_string_lossy() }));

        // Someone moves a part by hand in WoodSketch and saves.
        let mut theirs = crate::load(&path).unwrap();
        // A board rather than a loose rectangle, so this test is about the two of them writing
        // to one file and nothing else: geometry in no group is a loss a recipe can't carry, and
        // `open` rightly refuses to edit a drawing holding any.
        theirs
            .add_board(
                &woodsketch_doc::board::Board {
                    origin: glam::DVec3::new(0.0, 20.0, 0.0),
                    length_dir: glam::DVec3::X,
                    width_dir: glam::DVec3::Y,
                    length: 9.0,
                    width: 9.0,
                    thickness: 0.75,
                },
                None,
            )
            .expect("a board");
        woodsketch_doc::file::save(theirs.scene(), &path).unwrap();
        let after_theirs = std::fs::read_to_string(&path).unwrap();

        // The next edit is refused whole, and their file is untouched.
        let shelf = json!({ "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75] });
        let refused = call_tool(&mut session, 3, "add_part", json!({ "part": shelf }));
        assert_eq!(refused["isError"], true, "{refused}");
        assert!(said(&refused).contains("changed since this session last wrote it"), "{refused}");
        assert!(said(&refused).contains("`open`") && said(&refused).contains("`save`"), "it says how to go on: {refused}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_theirs, "their work is still there");
        assert!(!session.recipe.as_ref().unwrap().parts.iter().any(|p| p.name == "Shelf"), "nothing changed here either");

        // `open` takes their changes, and editing follows the file again. Reading a drawing back
        // names its materials after themselves ("Red Oak" -> red_oak), so use what came back.
        call_tool(&mut session, 4, "open", json!({ "path": path.to_string_lossy() }));
        let material = first_material(&session);
        let shelf = json!({ "name": "Shelf", "material": material, "size": [20, 11.25, 0.75] });
        let added = call_tool(&mut session, 5, "add_part", json!({ "part": shelf }));
        assert_eq!(added["isError"], false, "{added}");
        assert_ne!(std::fs::read_to_string(&path).unwrap(), after_theirs, "the edit reached the file");

        // Saving over a changed file is allowed, since asking to save says where it belongs.
        let mut ours = crate::load(&path).unwrap();
        ours.add_board(
            &woodsketch_doc::board::Board {
                origin: glam::DVec3::new(0.0, 40.0, 0.0),
                length_dir: glam::DVec3::X,
                width_dir: glam::DVec3::Y,
                length: 6.0,
                width: 6.0,
                thickness: 0.75,
            },
            None,
        )
        .expect("a board");
        woodsketch_doc::file::save(ours.scene(), &path).unwrap();
        let saved = call_tool(&mut session, 6, "save", json!({ "path": path.to_string_lossy() }));
        assert_eq!(saved["isError"], false, "{saved}");
        assert!(said(&saved).contains("replaced changes"), "it says it overwrote: {saved}");
        // And editing works again straight after.
        let more = call_tool(&mut session, 7, "change_part", json!({ "name": "Shelf", "changes": { "size": [22, 11.25, 0.75] } }));
        assert_eq!(more["isError"], false, "{more}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sketchup_model_or_a_recipe_is_never_written_over() {
        // `open` takes .skp and recipe .json too. Those are sources: writing drawing JSON over a
        // SketchUp model would destroy it, so they don't become the file edits are saved to.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let recipe_path = dir.join("bench.json");
        let recipe = json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [{ "name": "Top", "material": "oak", "size": [48, 20, 1.5] }],
        });
        std::fs::write(&recipe_path, recipe.to_string()).unwrap();
        let before = std::fs::read_to_string(&recipe_path).unwrap();

        let mut session = Session::default();
        let opened = call_tool(&mut session, 1, "open", json!({ "path": recipe_path.to_string_lossy() }));
        assert_eq!(opened["isError"], false, "{opened}");
        assert_eq!(session.path, None, "a recipe isn't a place to write");
        assert!(said(&opened).contains("`save` the drawing somewhere"), "{opened}");

        let leg = json!({ "name": "Leg", "material": first_material(&session), "size": [28, 3, 3], "length": "z" });
        let added = call_tool(&mut session, 2, "add_part", json!({ "part": leg }));
        assert_eq!(added["isError"], false, "{added}");
        assert_eq!(std::fs::read_to_string(&recipe_path).unwrap(), before, "the recipe file is untouched");

        assert!(is_drawing(Path::new("a.woodsketch")) && is_drawing(Path::new("OLD.SCRAFT")));
        assert!(!is_drawing(Path::new("model.skp")) && !is_drawing(Path::new("r.json")) && !is_drawing(Path::new("plain")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parts_already_drawn_can_be_grouped_without_rebuilding() {
        // From real use: asked to "group the drawer together", the assistant had no tool for it
        // and rewrote the whole recipe through `build` — which let go of the file, so the app
        // quietly stopped following along.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-group-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("chest.woodsketch");

        let mut session = Session::default();
        call_tool(
            &mut session,
            1,
            "build",
            json!({ "recipe": { "parts": [
            { "name": "Drawer Front", "size": [20, 6, 0.75] },
            { "name": "Drawer Side L", "size": [18, 6, 0.5] },
            { "name": "Drawer Side R", "size": [18, 6, 0.5] },
            { "name": "Case Side", "size": [24, 20, 0.75] },
        ] } }),
        );
        call_tool(&mut session, 2, "save", json!({ "path": path.to_string_lossy() }));
        let before = std::fs::read_to_string(&path).unwrap();

        let drawer = json!({ "name": "Drawer", "parts": ["Drawer Front", "Drawer Side L", "Drawer Side R"], "moves": true });
        let grouped = call_tool(&mut session, 3, "add_group", json!({ "group": drawer }));
        assert_eq!(grouped["isError"], false, "{grouped}");
        assert!(said(&grouped).contains("Grouped 3 part(s) into the group Drawer"), "{grouped}");
        // The point of the tool: the drawing still belongs to its file, so the app keeps up.
        assert_eq!(session.path.as_deref(), Some(path.as_path()), "still saving to its file");
        assert_ne!(std::fs::read_to_string(&path).unwrap(), before, "the group reached the file");
        assert_eq!(session.recipe.as_ref().unwrap().groups.len(), 1);

        // A part belongs to one group, a name is used once, and parts must exist.
        let again = call_tool(&mut session, 4, "add_group", json!({ "group": { "name": "Box", "parts": ["Drawer Front"] } }));
        assert_eq!(again["isError"], true);
        assert!(said(&again).contains("already in"), "{again}");
        let taken = call_tool(&mut session, 5, "add_group", json!({ "group": { "name": "Drawer", "parts": ["Case Side"] } }));
        assert_eq!(taken["isError"], true);
        assert!(said(&taken).contains("already the name of"), "{taken}");
        let unknown = call_tool(&mut session, 6, "add_group", json!({ "group": { "name": "Lid", "parts": ["Nothing"] } }));
        assert_eq!(unknown["isError"], true);
        assert!(said(&unknown).contains("No part named"), "{unknown}");
        let empty = call_tool(&mut session, 7, "add_group", json!({ "group": { "name": "Lid", "parts": [] } }));
        assert_eq!(empty["isError"], true);

        // A component is named as one, and `remove` takes a group out again.
        let doors = json!({ "name": "Door", "parts": ["Case Side"], "component": true });
        let made = call_tool(&mut session, 8, "add_group", json!({ "group": doors }));
        assert!(said(&made).contains("into the component Door"), "{made}");
        assert_eq!(call_tool(&mut session, 9, "remove", json!({ "name": "Drawer" }))["isError"], false);
        assert!(session.recipe.as_ref().unwrap().parts.iter().any(|p| p.name == "Drawer Front"), "its parts stay");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn building_a_new_drawing_lets_go_of_the_old_file() {
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-rebuild-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("first.woodsketch");
        let mut session = Session::default();
        call_tool(&mut session, 1, "build", json!({ "recipe": { "parts": [{ "name": "A", "size": [10, 10, 1] }] } }));
        call_tool(&mut session, 2, "save", json!({ "path": path.to_string_lossy() }));
        assert!(session.path.is_some());
        let first = std::fs::read_to_string(&path).unwrap();

        // A different project: the old file isn't this drawing's any more.
        let rebuilt = call_tool(&mut session, 3, "build", json!({ "recipe": { "parts": [{ "name": "B", "size": [20, 20, 2] }] } }));
        assert_eq!(session.path, None, "it let go of the file");
        // It must say so: a build that quietly stops the app following looks like it froze.
        assert!(said(&rebuilt).contains("no longer saved to"), "{rebuilt}");
        assert!(said(&rebuilt).contains("`save`"), "and says what to do: {rebuilt}");
        assert_eq!(call_tool(&mut session, 4, "add_part", json!({ "part": { "name": "C", "size": [5, 5, 1] } }))["isError"], false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first, "the first project's file is untouched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A drawing is measured in what its maker chose (View > Units). Reading it back writes its
    /// lengths in inches, so the rebuild is a drawing in inches, and every edit used to hand
    /// somebody's millimeter drawing back to them that way.
    #[test]
    fn an_edit_leaves_the_drawing_in_its_own_units() {
        use woodsketch_doc::units::Units;
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-units-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let board = recipe::parse(r#"{ "parts": [{ "name": "Side", "size": [30, 12, 0.75] }] }"#).unwrap();
        // `None` is a drawing from somewhere with no unit of its own, which follows the app.
        for units in [Some(Units::Millimeters), Some(Units::FeetInches), Some(Units::Inches), None] {
            let path = dir.join(format!("{units:?}.woodsketch"));
            let mut doc = recipe::build(&board).unwrap();
            doc.edit_scene(|scene, _| scene.units = units);
            woodsketch_doc::file::save(doc.scene(), &path).unwrap();
            let in_file = || crate::load(&path).unwrap().scene().units;
            assert_eq!(in_file(), units, "the file says so to begin with");

            let mut session = Session::default();
            assert_eq!(call_tool(&mut session, 1, "open", json!({ "path": path.to_string_lossy() }))["isError"], false);
            let shelf = json!({ "name": "Shelf", "size": [10, 5, 0.75], "at": [0, 0, 10] });
            let added = call_tool(&mut session, 2, "add_part", json!({ "part": shelf }));
            assert_eq!(added["isError"], false, "{added}");
            assert_eq!(in_file(), units, "and after an edit");
            assert!(!session.drawing.as_mut().unwrap().undo(), "restoring units shouldn't copy the drawing into undo history");
            // The session goes on speaking inches, as the recipe it is editing does.
            assert!(said(&added).contains('"') && !said(&added).contains(" mm"), "{added}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sizes somebody can buy are theirs to say (the Materials panel), and so is their saw's
    /// kerf. An edit rebuilds the drawing from its recipe, so while a recipe had nowhere for them
    /// every edit put the US defaults back, and a cut list that had just worked in 12 mm plywood
    /// went back to having no stock to cut it from.
    #[test]
    fn an_edit_keeps_the_stock_sizes_and_the_kerf() {
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-stock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cabinet.woodsketch");
        let recipe = r#"{
            "units": "mm",
            "materials": [{ "id": "ply", "library": "Pine Plywood" }],
            "parts": [{ "name": "Side", "material": "ply", "size": [2440, 1220, 12] }]
        }"#;
        let mut doc = recipe::build(&recipe::parse(recipe).unwrap()).unwrap();
        let ply = doc.scene().materials().next().expect("the plywood").0;
        doc.edit_material(ply, |m| {
            m.standard.thicknesses = [6.0, 12.0, 18.0].map(|t| t / 25.4).to_vec();
            m.standard.sheets = vec![(2440.0 / 25.4, 1220.0 / 25.4)];
        });
        doc.set_cut_settings(woodsketch_doc::cutplan::Settings { kerf: 3.0 / 25.4 });
        let standard = doc.scene().material(ply).unwrap().standard.clone();
        woodsketch_doc::file::save(doc.scene(), &path).unwrap();

        let mut session = Session::default();
        assert_eq!(call_tool(&mut session, 1, "open", json!({ "path": path.to_string_lossy() }))["isError"], false);
        let shelf = json!({ "name": "Shelf", "material": first_material(&session), "size": ["336mm", "313mm", "12mm"], "at": [0, 0, 10] });
        let added = call_tool(&mut session, 2, "add_part", json!({ "part": shelf }));
        assert_eq!(added["isError"], false, "{added}");

        let after = crate::load(&path).unwrap();
        let after = after.scene();
        assert_eq!(after.materials().next().expect("the plywood").1.standard, standard, "the sizes it is sold in");
        assert_eq!(after.cut_settings.kerf, 3.0 / 25.4, "and the saw's kerf");
        // The original side fills its sheet exactly. Even rounding it to 96.063 inches
        // on read-back would make it too long to cut.
        let plans = woodsketch_doc::cutplan::plan_all(after, &woodsketch_doc::cutlist::cut_list(after));
        let plan = plans[0].as_ref().unwrap();
        assert!(plan.unplaced.is_empty(), "{plan:?}");
        assert_eq!(plan.stocks.len(), 2);

        // And an assistant can say them too, without forgetting the ones it doesn't mention.
        let thicker = json!({ "material": "Pine Plywood", "stock": { "thicknesses": ["12mm", "21mm"] } });
        let changed = call_tool(&mut session, 3, "change_stock", thicker);
        assert_eq!(changed["isError"], false, "{changed}");
        let after = crate::load(&path).unwrap();
        let sold = &after.scene().materials().next().expect("the plywood").1.standard;
        let thick: Vec<f64> = sold.thicknesses.iter().map(|t| (t * 25.4 * 1e6).round() / 1e6).collect();
        assert_eq!(thick, [12.0, 21.0]);
        assert_eq!(sold.sheets, standard.sheets);
        let unknown = call_tool(&mut session, 4, "change_stock", json!({ "material": "Teak", "stock": { "thicknesses": [1] } }));
        assert!(unknown["isError"] == true && said(&unknown).contains("pine_plywood"), "it names the ones there are: {unknown}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stock_can_change_for_materials_supplied_by_templates_and_components() {
        let mut session = Session::default();
        let recipe = json!({
            "units": "mm",
            "materials": [{ "id": "plywood", "library": "Cherry" }],
            "templates": [{ "kind": "cabinet", "sizes": { "back": true } }],
            "components": [{ "recipe": {
                "materials": [{ "id": "panel", "name": "Veneer", "kind": "sheet", "stock": { "sheets": [[80, 40]] } }],
                "parts": [{ "name": "Panel", "material": "panel", "size": [20, 10, 0.5] }]
            }}]
        });
        let built = call_tool(&mut session, 1, "build", json!({ "recipe": recipe }));
        assert_eq!(built["isError"], false, "{built}");
        let ply = call_tool(&mut session, 2, "change_stock", json!({ "material": "Plywood", "stock": { "sheets": [[2440, 1220]] } }));
        assert_eq!(ply["isError"], false, "{ply}");
        let panel = call_tool(&mut session, 3, "change_stock", json!({ "material": "Veneer", "stock": { "thicknesses": [12] } }));
        assert_eq!(panel["isError"], false, "{panel}");
        let scene = session.drawing.as_ref().unwrap().scene();
        let list = cutlist::cut_list(scene);
        let sold = |name: &str| &list.materials.iter().find(|m| m.name == name).unwrap().standard;
        assert_eq!(sold("Plywood").sheets, [(2440.0 / 25.4, 1220.0 / 25.4)]);
        assert_eq!(sold("Veneer").thicknesses, [12.0 / 25.4]);
        assert_eq!(sold("Veneer").sheets, [(80.0, 40.0)], "unchanged in the outer recipe's units");
        let materials = &session.recipe.as_ref().unwrap().materials;
        assert_eq!(materials[0].stock, None, "the original id still belongs to Cherry");
        assert!(materials.iter().any(|m| m.id == "plywood_2"));

        let path = std::env::temp_dir().join(format!("woodsketch-cabinet-stock-{}.woodsketch", std::process::id()));
        assert_eq!(call_tool(&mut session, 4, "save", json!({ "path": path }))["isError"], false);
        assert_eq!(call_tool(&mut session, 5, "open", json!({ "path": path }))["isError"], false);
        let ply = call_tool(&mut session, 6, "change_stock", json!({ "material": "Plywood", "stock": { "thicknesses": [0.25] } }));
        assert_eq!(ply["isError"], false, "{ply}");
        let doc = crate::load(&path).unwrap();
        let stock = &doc.scene().materials().find(|(_, m)| m.name == "Plywood").unwrap().1.standard;
        assert_eq!(stock.thicknesses, [0.25]);
        assert_eq!(stock.sheets, [(2440.0 / 25.4, 1220.0 / 25.4)]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_edit_leaves_the_view_the_axes_and_what_was_put_away_as_the_drawing_was_left() {
        // A drawing remembers where its camera stood (`doc::file`), and an edit here rebuilds it
        // from the recipe, which says nothing about cameras. Without carrying it over, every
        // assistant edit would quietly write the person's view out of their own file -- and
        // because the app keeps its camera through a reload, they would only find out the next
        // time they opened the drawing.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bench.woodsketch");

        // Saved by the app, looked at from somewhere particular.
        let camera = woodsketch_view::OrbitCamera { target: glam::Vec3::new(4.0, -9.0, 2.0), distance: 52.0, yaw: 1.7, pitch: 0.6, fov_y: 0.6 };
        let axes = woodsketch_doc::axes::Axes::new(glam::DVec3::new(2.0, 0.0, 0.0), glam::DVec3::new(1.0, 1.0, 0.0), glam::DVec3::Y).unwrap();
        let mut doc = woodsketch_doc::Document::default();
        // A board rather than loose geometry: this test is about what a recipe can't say at all,
        // and loose geometry is carried now.
        doc.add_board(
            &woodsketch_doc::board::Board {
                origin: glam::DVec3::ZERO,
                length_dir: glam::DVec3::X,
                width_dir: glam::DVec3::Y,
                length: 30.0,
                width: 12.0,
                thickness: 0.75,
            },
            None,
        )
        .expect("a board");
        doc.set_camera(camera.clone());
        doc.set_axes(axes);
        // A mark to lay out against, and the marks put away (View > Guides and its neighbours):
        // the guide itself is in the recipe, whether it is shown is not.
        doc.edit(|m| m.add_guide(woodsketch_doc::Guide::Point(glam::DVec3::new(6.0, 3.0, 0.75))));
        doc.set_guides_hidden(true);
        doc.set_text_hidden(true);
        woodsketch_doc::file::save(doc.scene(), &path).unwrap();

        let view_in = |p: &std::path::Path| woodsketch_doc::file::from_str(&std::fs::read_to_string(p).unwrap()).unwrap().camera;
        assert_eq!(view_in(&path), Some(camera.clone()), "the drawing starts with a view");

        let mut session = Session::default();
        let opened = call_tool(&mut session, 1, "open", json!({ "path": path.to_string_lossy() }));
        assert_eq!(opened["isError"], false, "{opened}");
        let added = call_tool(&mut session, 2, "add_part", json!({ "part": { "name": "Leg", "size": [30, 3, 3], "length": "z" } }));
        assert_eq!(added["isError"], false, "{added}");

        assert_eq!(view_in(&path), Some(camera), "the edit wrote the drawing's view away");
        let after = session.drawing.as_ref().expect("the drawing is open");
        assert_eq!(after.axes(), axes, "and its axes with it");
        assert_eq!(after.scene().root.model.guides().count(), 1, "the guide came through the rebuild");
        assert!(after.scene().guides_hidden, "and is still put away");
        assert!(after.scene().text_hidden);
        assert!(!after.scene().dimensions_hidden, "which was never hidden");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_edit_is_written_back_to_the_file_so_the_app_can_follow() {
        // Issue #6: the drawing on screen never saw the assistant's changes. Once a file has
        // been named, each edit is saved to it, and the app (watching the file) reloads.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bench.woodsketch");

        let mut session = Session::default();
        let recipe = json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [{ "name": "Top", "material": "oak", "size": [60, 24, 1.5] }],
        });
        call_tool(&mut session, 1, "build", json!({ "recipe": recipe }));
        assert_eq!(session.path, None, "nowhere to save to yet");

        // Building alone writes nothing: there is no file until one is named.
        assert!(!path.exists());
        let parts = |p: &std::path::Path| {
            let scene = woodsketch_doc::file::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            woodsketch_doc::Document::from_scene(scene).view().model().faces().count()
        };

        let saved = call_tool(&mut session, 2, "save", json!({ "path": path.to_string_lossy() }));
        assert_eq!(saved["isError"], false, "{saved}");
        assert!(said(&saved).contains("saved here as they're made") || said(&saved).contains("as they're made"), "{saved}");
        assert_eq!(session.path.as_deref(), Some(path.as_path()), "the file is remembered");
        let one_part = parts(&path);

        // An edit, with no save call: it lands in the file by itself.
        let leg = json!({ "name": "Leg", "material": "oak", "size": [30, 3, 3], "length": "z" });
        let added = call_tool(&mut session, 3, "add_part", json!({ "part": leg }));
        assert_eq!(added["isError"], false, "{added}");
        assert!(parts(&path) > one_part, "the new part reached the file without asking");

        // An edit that doesn't build leaves the file alone, as it leaves the drawing alone.
        let before = std::fs::read_to_string(&path).unwrap();
        let broken = call_tool(&mut session, 4, "add_joint", json!({ "joint": { "kind": "dado", "part": "Leg", "into": "Nothing" } }));
        assert_eq!(broken["isError"], true);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "a failed edit writes nothing");

        // `open` names the file too, so changes to something opened follow it back.
        let mut next = Session::default();
        call_tool(&mut next, 1, "open", json!({ "path": path.to_string_lossy() }));
        assert_eq!(next.path.as_deref(), Some(path.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_says_nothing_on_stdout_because_that_is_the_protocol() {
        // `woodsketch-cli save` prints what it wrote; the MCP server must not, since its stdout
        // carries JSON-RPC. The answer goes in the reply instead.
        let dir = std::env::temp_dir().join(format!("woodsketch-mcp-quiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("quiet.woodsketch");
        let mut session = Session::default();
        call_tool(&mut session, 1, "build", json!({ "recipe": { "parts": [{ "name": "Shelf", "size": [20, 10, 0.75] }] } }));
        let out = handle(
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "save", "arguments": { "path": path.to_string_lossy() } } })
                .to_string(),
            &mut session,
        );
        // Every message out is JSON-RPC; nothing stray rides along.
        for message in &out {
            assert_eq!(message["jsonrpc"], "2.0", "{message}");
        }
        assert!(path.exists(), "it did save");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_agent_changes_the_drawing_a_piece_at_a_time() {
        let mut session = Session::default();
        let recipe = json!({
            "materials": [{ "id": "oak", "library": "Red Oak" }],
            "parts": [
                { "name": "Side", "material": "oak", "size": [30, 11.25, 0.75], "length": "z", "width": "y" },
                { "name": "Shelf", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 12] }
            ]
        });
        call_tool(&mut session, 1, "build", json!({ "recipe": recipe }));
        // A second shelf, a joint, the first shelf moved up, a profile.
        let shelf = json!({ "name": "Shelf 2", "material": "oak", "size": [20, 11.25, 0.75], "at": [0.75, 0, 24] });
        assert_eq!(call_tool(&mut session, 2, "add_part", json!({ "part": shelf }))["isError"], false);
        let joint = call_tool(&mut session, 3, "add_joint", json!({ "joint": { "kind": "dado", "part": "Shelf 2", "into": "Side" } }));
        assert!(said(&joint).contains("Joints: 1 dado"), "{joint}");
        assert_eq!(call_tool(&mut session, 4, "change_part", json!({ "name": "Shelf", "changes": { "at": [0.75, 0, 6] } }))["isError"], false);
        let profile =
            call_tool(&mut session, 5, "add_profile", json!({ "profile": { "part": "Shelf", "profile": "chamfer", "size": 0.125, "around": "top" } }));
        assert_eq!(profile["isError"], false, "{profile}");
        let now = call_tool(&mut session, 6, "recipe", json!({}));
        assert!(said(&now).contains("\"Shelf 2\"") && said(&now).contains("chamfer"));
        // An edit that doesn't build changes nothing.
        let broken = call_tool(&mut session, 7, "add_joint", json!({ "joint": { "kind": "dado", "part": "Shelf", "into": "Nothing" } }));
        assert_eq!(broken["isError"], true);
        assert!(said(&broken).contains("nothing changed"));
        assert_eq!(session.recipe.as_ref().unwrap().joints.len(), 1);
        assert_eq!(call_tool(&mut session, 8, "remove", json!({ "name": "Shelf 2" }))["isError"], false);
        assert!(session.recipe.as_ref().unwrap().joints.is_empty(), "its joint went with it");
    }

    #[test]
    fn resources_prompts_and_progress() {
        let mut session = Session::default();
        let list = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }));
        assert_eq!(list["result"]["resources"].as_array().unwrap().len(), 3);
        let schema = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": { "uri": "woodsketch://recipe-schema" } }));
        assert!(schema["result"]["contents"][0]["text"].as_str().unwrap().contains("PartSpec"));
        let guide = ask(&mut session, json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/read", "params": { "uri": "woodsketch://guide" } }));
        assert!(guide["result"]["contents"][0]["text"].as_str().unwrap().contains("recipe"));
        let prompt = ask(
            &mut session,
            json!({ "jsonrpc": "2.0", "id": 4, "method": "prompts/get", "params": { "name": "design", "arguments": { "project": "a walnut side table" } } }),
        );
        assert!(prompt["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("a walnut side table"));
        // Progress, for a client that asks for it, before the answer.
        let out = handle(
            &json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "guide", "arguments": {}, "_meta": { "progressToken": "p1" } } })
                .to_string(),
            &mut session,
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["method"], "notifications/progress");
        assert_eq!(out[2]["id"], 5);
        // A build says each step: two parts and a joint.
        let recipe = json!({ "parts": [
            { "name": "Side", "size": [30, 12, 0.75], "length": "z", "width": "y" },
            { "name": "Shelf", "size": [20, 12, 0.75], "at": [0.75, 0, 10] }
        ], "joints": [{ "kind": "let_in", "part": "Shelf", "into": "Side" }] });
        let out = handle(&json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "build", "arguments": { "recipe": recipe }, "_meta": { "progressToken": "p2" } } }).to_string(), &mut session);
        let steps: Vec<(u64, u64, &str)> = out[..out.len() - 1]
            .iter()
            .map(|m| (m["params"]["progress"].as_u64().unwrap(), m["params"]["total"].as_u64().unwrap(), m["params"]["message"].as_str().unwrap()))
            .collect();
        assert_eq!(steps.len(), 5, "{steps:?}");
        assert_eq!(steps[3], (2, 3, "Building: joints[0] (let_in, Shelf into Side)"));
        assert_eq!(steps[4], (3, 3, "Done"));
        assert_eq!(out[5]["result"]["isError"], false, "{}", out[5]);
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
