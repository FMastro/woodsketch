# Backlog

Things we deliberately skipped or know are incomplete, to come back to. Grouped by category, the
categories in the recommended order, and the items in each in the order to do them. Remove items
when they're done (mention them in the commit); add what a feature leaves out.

**This file is published.** `scripts/make-roadmap.py` renders it as woodsketch.net/roadmap on
every push to main that touches it, so write items for anyone to read, and keep the summary
table's totals right -- CI fails when a total disagrees with the items under it.

**Next:** nothing is singled out. The categories are in the recommended order and the items in
each are in the order to do them, so the top of a category is where to look; read "Not planned"
at the end before picking, since what is missing from here is sometimes missing on purpose.

Each item has a relative effort in points (modified Fibonacci: 1, 2, 3, 5, 8, 13, 21, 40, 100).
A 1 is a quick tweak; a 3 is about a focused hour or two; an 8 is a feature-sized change like a
new joint; a 21 is a milestone like the SketchUp reader; 40 and 100 are projects of their own.

## Summary (recommended order)
| # | Category | Points | Why here |
|---|---|---|---|
| 1 | Build sheets and assembly | 13 | The Steps panel, now the derived sequence is in |
| 2 | Joinery | 71 | Closes gaps in the core woodworking feature |
| 3 | Templates | 134 | Fast wins on the built-in templates; the parametric ones are in |
| 4 | Drawers, doors and hardware | 84 | Rounds out cabinets |
| 5 | Agent-ready | 10 | Nothing is packaged for Claude |
| 6 | Release polish | 41 | Both platforms signed; the rest is packaging and reach |
| 7 | Start page and samples | 14 | What someone sees in the first minute |
| 8 | Importing | 228 | DXF is in, blocks and all; dimensions and text next, then more of what people already have |
| 9 | Cut list and materials | 179 | Better buying and cutting |
| 10 | Wood movement | 23 | Fewer false warnings, clearer results |
| 11 | Edge profiles | 76 | More bits, profiles on any board |
| 12 | Parts and boards | 11 | Small drawing conveniences |
| 13 | Modeling tools | 119 | SketchUp parity for general modeling |
| 14 | Groups, components and tags | 65 | Organizing bigger projects |
| 15 | UI | 104 | Comfort and polish |
| 16 | Rendering and performance | 66 | Shadows and the sun first; the rest is only pressing for very big models |
| 17 | Export | 54 | More ways out (CNC, other apps) |
| 18 | Later | 100 | Separate projects |
| | **All** | **1392** | |

## 1. Build sheets and assembly
Done: a page per part (size, stock, three dimensioned views, steps in shop order); assembly pages
(exploded drawing with leader lines and glue-up order per assembly, sub-assemblies first, hardware
at the step it's used); hidden lines dashed in the part views; each cut once with how many; alike
and mirrored parts on one page; glue-up boards drawn; reference face and edge picked on the model
(Entity Info > Pick) and each cut placed from them on the sheet; File > Print Build Sheets. Profiles
drawn and named on the views; each cut's place, length and depth dimensioned; a reference end;
the face mark's loop and the edge mark's caret on the views and the model; leaders that keep clear
of other parts; hardware on two parts names both; parts alike but drawn differently share a
sheet; which copies take which part. A glue-up order for parts with no joints
made (taken as butt joints); a picture for each step; parts at an angle touch only where their faces
meet. Step pictures pull each part out the way it goes in; butt joints say where the
screws go; leaders bend around parts in their way; past four places, a table of where the cuts are. A part
at an angle slides out along its own axes too. A sheet shared by two designs of one part says
which way round it is drawn and which readings reverse for the other, worked out from the
reference marks each has, so a step about the other can't read as if it disagreed with the page. The staged sequence: each step carries the joints it
makes, said from both sides, with what is cut in each part and where, measured from that part's own
reference face, edge and end and read by the same reckoning the part's sheet uses, so the layout on
the page can't drift from the drawing (#15, which is why it was asked for); each part's letter links
to its sheet.
1. [13] A Steps panel that owns the order and the notes and generates the document, rather than
   anyone editing the document itself: drag a step, group a few as "the doors", a note against
   one. The plan hangs on the parts and joints a step is about, never on step numbers -- a note
   on "step 4" lands on the wrong step as soon as a shelf is added, while one on "where the left
   stile meets the bottom rail" survives any reordering, and when that joint goes the note goes
   with it and says so. Ordering likewise: "the doors after the case", not "1, 2, 3, 4", so parts
   added later fall where the worked-out order puts them instead of breaking the list. That turns
   a change flag on every step into a short list of notes whose parts have gone, which is a
   dialog rather than a model. The derived half above is worth having first and may be enough
   (#15, both asked on the issue). What makes this creep is wanting each stage's picture beside
   the list while arranging it, so settle that before starting.

## 2. Joinery
Done: dado, groove, rabbet, mortise and tenon (through, haunched), dovetails (through,
half-blind), dowels, biscuits, loose tenons, splines, pocket screws, box joint, half-lap, cut
where parts overlap; angled mortise and tenon and housings; Change and Remove; fit allowances on
mortises (haunched and angled too), dowel holes and slots; dovetail pin widths (hand-cut spacing);
Entity Info lists each cut once, saying where it is when two read alike; angled joints on every
copy of a shared component (or only the one picked); removing a joint from a part changed by
hand elsewhere (an angled one refuses, keeping the change); pocket holes drilled (a 3/8" bore at
15Â° stepping to a pilot out of the end's middle, with `doc::solid`'s subtraction); a loose
tenon's size, its depth in each part and its setting-out chosen in a recipe, in whole
millimeters; a center for each mortise, and the depths the joiner can be set to, so it takes a
pair of those rather than what the stock works out to (#16).
1. [8] Removing a joint from a part changed by hand right where the joint is, or an angled or
   drilled (pocket hole) joint after any hand change (refused: use Undo).
2. [3] Pocket holes: set how far in from the edges and how far apart they go (spread evenly
   now), and the bigger bit for 1 1/2" stock (the same 3/8" bore now).
3. [13] Sliding and lapped dovetails.
4. [13] Joining parts in different groups (both must be side by side now).
5. [13] Angled dowels, half-laps and dovetails (`doc::solid` can drill and cut them now).
6. [21] Compound angles, and a second angled joint on a part already cut at an angle in
   another plane.

## 3. Templates
Done: cabinet (drawers and doors in its openings, adjustable shelves, hinge side), door, drawer,
face frame (middle rails), table (leg, apron and top sizes); wood and stock choices; Change size.
A new template is carried by Move until a click puts it down, as a paste is, so it goes where you
want it. Parametric components (#9): a recipe's `parameters` with arithmetic in any length or count
(`doc::expr`), a group that keeps the recipe it was built from and is built again when one of its
numbers changes (resizing one copy makes it its own; one edited by hand refuses until told twice),
the Sizes panel holding either a template's sizes or a component's numbers, and reading a group
somebody drew back into a recipe so its sizes can be named. Reading SketchUp's own dynamic
attributes on import is deliberately not here: its formulas speak to its own attribute model, and
under the clean-room rule that is a research project on published documentation, not a feature.
1. [3] Drill the rows of shelf-pin holes in the sides for adjustable shelves.
2. [3] Drawer: notch the bottom's corners around the corner joints.
3. [5] Choose the still-fixed sizes: 1/4" backs, bottoms and door panels; 3/4" fronts and
   doors; 3/4" aprons; 1/2" drawer boxes.
4. [5] Cabinet: back set in a rabbet, not applied over the back edges.
5. [5] Drawer: an applied false front.
6. [3] Face frame: mullions (upright dividers).
7. [5] Table: set the tenon's size by hand (it follows the leg now).
8. [5] Cabinet: a toe kick.
9. [8] Cabinet: dividers.
10. [8] Cabinet: a face frame.
11. [8] Table: stretchers.
12. [8] Table: a drawer.
13. [13] A bookcase template.
14. [13] A workbench template.
15. [21] A bed template.
16. [21] Change size keeps edits made inside the group by hand (it rebuilds from scratch now; the
    button warns).

## 4. Drawers, doors and hardware
Done: drawers on side-mount slides, doors (slab or frame-and-panel, overlay or inset, concealed
hinges), pulls and knobs, shelf pins, all counted in the cut list's hardware.
1. [3] Pairs of doors: choose where they hinge (always at the outsides now).
2. [5] Place and size pulls by hand (5" bars or knobs, centered now; two over 24").
3. [5] Hardware prices.
4. [8] Hinges drawn properly: the cup bored in the door and a mounting plate; more hinge kinds.
5. [8] Undermount slides; choosing a slide and its clearances.
6. [8] Screws.
7. [8] Placing hardware on parts drawn by hand.
8. [13] Solid raised panels in frame-and-panel doors, sized for wood movement (1/4" plywood now).
9. [13] Drawers and doors in a hand-drawn cabinet's openings (click an opening).
10. [13] Face-frame cabinets (fronts set in a face frame).

## 5. Agent-ready
Done: project recipes (`doc::recipe`: materials, parts as boxes, templates, joints, tags, groups;
every problem named by item), `woodsketch-cli` (build, summary, cutlist, cutsheet, buildsheets,
movement, export, render to PNG headless) installed beside the app, an MCP server
(`woodsketch-cli mcp`), and the guide for agents (`docs/AGENTS.md`, llms.txt on the site). Recipes with copies,
turns, grain and cut, reference faces, profiles and angled joints; any drawing read back as a
recipe (`recipe_of`, `woodsketch-cli recipe`, MCP `open`) that builds it again; editing piece by
piece over MCP (`add_part`, `change_part`, `remove`, `add_joint`, `remove_joint`, `add_profile`,
`recipe`), each rebuilt and refused whole if it doesn't build; a JSON Schema (`schema`, and an MCP
resource with the guide); a `design` prompt and progress notices; renders in the dark theme, from
any angle, with parts highlighted; the CLI alone as a zip per platform on each release. Every
joint keeps the sizes it was made with, wherever it was made. Shaped parts as outlines (with arcs and cut-outs) or their faces;
compound-angle turns; tags with folders and hidden ones (hidden things come back hidden), on
groups, templates and copies too; hardware parts; drawer and door groups; profiles on some edges;
render highlights at any depth; build progress step by step over MCP. The app follows a drawing
the MCP server is editing: it watches the open file, reloads it as one undo step, and the server
writes every edit back to the file it was opened from or saved to (#6). A drawing whose
read-back would lose something refuses edits rather than mangling them, saying so and taking
`"anyway": true`. Building is no longer quadratic in the drawing's size (`Document::start_building`:
no undo copy and no flattening per part), so an imported site of 886 parts rebuilds in a second
where it took 37 minutes, and a recipe writes one copy of a shape placed many times. A flat figure (an imported 2D tree or
cut-out) is carried as a part with no thickness and its own faces, rather than dropped. And
`open` no longer trusts that list of known gaps: it builds the recipe it just read and measures
what comes out against what went in (`doc::roundtrip`: overall size, cut-list parts, faces
carrying their own paint), so a loss nobody thought of in advance is caught and measured rather
than discovered in somebody's file. Geometry in no group -- a face nobody has grouped yet,
setting-out lines, an imported wireframe -- is carried as `Recipe::loose` and comes back loose
rather than as parts, since a part is a group and would put rows in somebody's cut list that
aren't in their drawing. Lines on no face are carried wherever they stand: on a part in the
part's own frame, so every copy keeps them, and on a group, which may be nothing but lines and
is still a group with a name in the Outliner -- an imported deck came back 8 5/8" shallower for
want of one such wireframe. They are counted by the round-trip check as well, since a line
drawn *through* a board reaches past nothing and would otherwise go with no number moving. And a part comes back face for face: a corner is written on
the grid the geometry was *drawn* at rather than a fixed hundredth-thousandth of an inch, since
one placed at a 2575th of the size it was drawn at had a notch of a thousandth and a half rounded
onto a single point -- 154 faces of the deck that nothing was built from and nothing said so.
The build now reports a face of a `shape` it couldn't make, and a part is only written as an
outline where the outline rebuilds face for face. And paint comes back where it was: `Instance::material` (what a board
is made of) and `Face::material` (paint laid on face by face, how an imported model arrives) look
alike and are not the same thing, and a recipe says which -- `PartSpec::paint` for a part painted
all over, `ShapeFace::material` for one painted unevenly, and the same again for a group painted
in one go and for the copy of a painted part that was left bare. On the imported deck that is
1,021,458 painted faces where every one of them used to come back bare. And somebody's
setting-out survives: guides, dimensions and text are
carried on the drawing, on a group and on a part (`Recipe::guides`, in the part's own frame and on
its definition, so a copy is marked out the way a copy is cut), which on that imported deck is all
40 of them where it was losing every one. The sizes a material is sold in and the saw's kerf are
carried too (`MaterialSpec::stock`, `Recipe::kerf`; `change_stock` over MCP), so a cut list set up
for what somebody's own yard sells survives an edit. Whether marks are put away is not in a recipe either,
so an edit carries that over as it carries the camera and the axes.

1. [1] Recipes carry a mark inside a template or a parametric component. Guides, dimensions
   and text are carried everywhere else now -- on the drawing, on a group and on a part -- but a
   template and a parametric component are written as their sizes, and a mark somebody drew
   inside one has nowhere to go. Said in the read-back's notes and measured by the round-trip
   check, so it is caught rather than lost quietly.
2. [5] Recipes carry a reference image, so an edit made through the MCP server keeps one. A
   recipe is text and a photo is not, and every MCP edit rebuilds the drawing from its recipe,
   so a reference image is dropped today -- said in the read-back's notes rather than in
   silence, but dropped.
3. [1] Submit the plugin to Claude's directory. It is built and validates clean
   (`plugin/woodsketch/`, `.claude-plugin/marketplace.json`, `apps/woodsketch/tests/plugin.rs`);
   what is left is pressing the button at claude.ai/directory/manage, which needs a paid plan and
   settles the listing's icon for good. Two reviewer holds are expected and are what driving an
   installed program looks like. `docs/CLAUDE-DIRECTORY.md` has the whole submission written out
   to be read first, including the one unresolved question (a `.sh` launcher on Windows).
4. [1] A millimeter drawing read back as a recipe is written in millimeters. `recipe_of` writes
   inches whatever the drawing is in, so `woodsketch-cli recipe` and then `build` gives a drawing
   in inches (an edit over MCP carries the units across itself), and an assistant reads 12 mm
   as 0.4724.
5. [2] Recipes carry the rest of a material: a library one's changed color, whether it has grain,
   and the species it moves like. An edit puts those back to what the library or the name says,
   as it did the stock sizes.

A live connection to the running app (MCP acting on the drawing on screen
rather than a copy on disk) was here and was dropped: the file-watching half already lands an
agent's edits in the open drawing as one undo step, and making every *read* go the same way is a
lot of socket, token and which-window-wins work to close a gap that only bites when somebody edits
by hand between an agent's write and its next read.

## 6. Release polish
Done: installers, auto-update, icons, release notes, the site's download links; Help > Report a
Problem / Send Feedback (GitHub issue forms, details with nothing private; fixed issues close
when their release is published); a crash is saved (with the calls that led there) and offered for a
report at the next start; reports name the OS version; Windows signing (Azure Artifact Signing,
signed in CI over OIDC with no stored key); macOS signing and notarization with an Apple
Developer ID, the app and the `.pkg` installer both (`docs/MACOS-SIGNING.md`); delta updates
(the previous release is fetched before packing, so an update is the difference, not the whole app)
and a `SHA256SUMS.txt` beside every release; woodsketch.net offers one Download button for the
computer you are on; on Windows, double-clicking a `.woodsketch` drawing opens it; a macOS DMG beside the `.pkg`,
signed, notarized and stapled like everything else Apple sees; woodsketch.net offers the DMG as the
Mac download, with the `.pkg` beside it; a `.deb` and an `.rpm` beside the Linux AppImage, which
also register the file type there, and declare the libraries the program loads at run time, which
no link table shows; Windows and Linux builds for Arm, each on its own
channel and signed as the rest are; the shell told when a file type is written, so Explorer
doesn't answer from memory; every download the site offers, Arm builds and Linux packages
included; crash
reports that name the calls that led there, with line numbers for WoodSketch's own code (the
symbols were being dropped from every package, so the list was empty); and a report for a stop that
left nothing behind, which is what a graphics driver crash or running out of memory looks like.
1. [5] `.woodsketch` file association on macOS: the bundle needs `CFBundleDocumentTypes`, and
   vpk has no setting for it. `--plist` replaces the whole Info.plist it generates, so taking
   that over means maintaining the bundle id, version and icon keys per build; worth looking
   for a lighter way first. Windows and Linux are done.
2. [1] The AppImage can't register the file type: unlike the `.deb` and `.rpm` it installs
   nothing, so this is a note telling people how, or a small script beside the download.
3. [2] A scheduled check of new reports (a daily routine that reads `from-app` issues and drafts
    fixes for review); now they're checked at the start of each session (CLAUDE.md).
4. [10] The rest of the User Guide. Done: `docs/guide` as an mdBook built in CI, the four
    woodworking pages that don't rot (grain and movement, the reference face and edge, choosing a
    joint, stock and the cut list), Your first project, Coming from SketchUp, and six **generated**
    reference pages -- tools and keys, joints, edge profiles, templates, materials and stock, wood
    movement by species -- written from the app by `crates/ui-egui/tests/guide.rs`, whose
    exhaustive `match`es stop it compiling until a new tool or joint has a line. Left: a
    walkthrough per area paired with a video (groups and components, tags, drawers and doors,
    cutting diagrams, build sheets, SketchUp import, export), and a page per tool once the UI
    settles -- guided by what `from-app` issues say people are confused by rather than guessed at.

5. [5] Screenshots for the guide made by the UI tests (egui_kittest snapshots of each step), so
    they're redone when the app changes instead of going stale.
6. [2] A failed staging write still closes the app, and the fix is upstream's to land.
    `egui-wgpu`'s `update_buffers` calls `panic!` when `Queue::write_buffer_with` hands back
    `None` -- a staging allocation the driver refused, which is what a lost device looks like
    (#22, on a GTX 1660 Ti with an empty drawing). `gpu::Trouble` hears the error wgpu reports a
    moment earlier, so the seatbelt is on and the next run moves off that backend by itself
    (0.1.92); the panic is simply past it, and both it and the painter that would skip the frame
    live inside `egui-wgpu` (0.37 the same), so there is nothing to catch from here.
    **It is known upstream and already has two pull requests**, so the answer is to wait for one
    rather than to vendor the crate: `emilk/egui#8450` and `#8265` are the issue (our report is a
    comment on the first), `#8452` falls back to `queue.write_buffer` exactly as we would have,
    and `#8952` logs it and skips the mesh for that frame, clearing the slices so `render()`
    doesn't trip on stale ones. What is left here: watch them, say so on #22 when one lands, take
    the egui upgrade that carries it, and drop the backend fall-back's extra work if it turns out
    the frame can simply be skipped. Vendoring `egui-wgpu` through `[patch.crates-io]` stays the
    answer only if both PRs die; autosave being prompt is what makes the wait affordable.
7. [13] Fetch a language when it is chosen, instead of building every one in. Japanese (#20)
    put 9.6 MB of font into every download, on all six platforms, for everyone, and the next
    language written in a script of its own costs that again. The catalogs are not the problem
    -- 60 KB each, and built in they can never go missing -- so this is about the fonts: View >
    Language fetches the face its script needs, keeps it in the settings folder beside the
    autosaves, and calls `fonts::install` again, with no restart (the language itself already
    switches live). What it has to answer: where they are hosted (release assets, which
    `releases.rs` already reads), what somebody with no network sees (English, saying why, not
    a window of empty boxes), how a download is checked before the app draws with it
    (`SHA256SUMS.txt` is written for every release already), and how the SIL Open Font License
    still ships with a font that is no longer inside the binary, since
    `THIRD-PARTY-NOTICES.md` is generated from what is there at build time. Against it: "one
    binary, nothing loose beside the app" is why the catalogs are built in at all, and a
    language that needs the network to appear is worst for the person who most needs it. Worth
    doing when the second non-Latin language lands, and not before -- one 9.6 MB font is a
    cost, two is a pattern.
8. [3] Hear a Windows shutdown as it happens, rather than working it out afterwards. Shutting
    down, restarting or signing out sends a window `WM_QUERYENDSESSION` and `WM_ENDSESSION`, and
    winit 0.30 handles fifty-two window messages without either of them, so Windows ends the
    process with no Rust code of ours running: `crash::ended` never fires, the note is left lying
    there, and the next start offers a crash that was somebody turning their computer off. macOS
    does not have this -- AppKit sends `applicationWillTerminate`, which reaches `on_exit` (#21,
    #27) -- so this is Windows and Linux only. 0.2.18 answers it after the fact instead
    (`graphics::Awake`: each run writes how long the machine had been up beside the clock, and the
    next run compares its own pair), which is conclusive where the machine stayed up and only
    suggestive where it went down, and a shutdown still costs a report nobody needed to send.
    Hearing it would also let `crash::ended` run, so the note would simply be gone. What is in the
    way: winit surfaces nothing, and its `with_msg_hook` hands over a `*const c_void` that cannot
    be read without `unsafe`, forbidden across this workspace -- and the hook sits on the message
    pump, where a message *sent* straight to the window procedure never arrives anyway. So the
    answer is a winit feature request for a session-end event, not a patch here.

## 7. Start page and samples
Done: the Start page (New in either unit, Open, Import, Recent, Samples) over an empty drawing
rather than in front of the app, Esc to leave, File > Start Page to come back; units saved with
the drawing; three samples built into the app as recipes (Bookshelf, Nightstand, Workbench),
each card saying what it demonstrates; a test that builds them all and checks their parts and
joints; a picture on every sample and recent card, drawn on a thread of its own on the app's own
GPU device, framed to fill the card and without the axes, and kept in the settings folder
between runs; six samples (Bookshelf, Nightstand, Workbench, Dining table, Kitchen run, Small
house), each checked for movement warnings as well as parts and joints; samples built on a
thread with a bar, since the house takes a couple of seconds.
1. [8] A Learn section beside Samples: each sample as a short tutorial, linked to the videos.
2. [2] The Cabinet template can't mark a solid top as free to move, so a table built from it
   warns about a top it has fastened across the grain; the Dining table sample is built from
   parts instead. Templates should set `free_to_move` on a solid top.
3. [1] The house's headers are single flat 2x stock: present, but only a token of the built-up
   pair or the 2x8 on edge a 38" opening really wants. The rake boards up the gable ends are
   missing too (the eaves themselves are closed now). Neither changes what the model shows.
4. [3] `scripts/make-house-sample.py` writes `samples/house.json`, because seven hundred stud
   positions are arithmetic. Nothing checks the file still matches the script, so a hand edit to
   one and not the other goes unnoticed. Run it in CI and diff.

Not a sample, deliberately: a chair (compound angles and sculpted parts, the hardest thing to
say in a recipe and the first to break when `doc::angled` changes, and it shows nothing a
woodworker comes here for).

The house was on this list for a while, turned down because its cut list is a lumber takeoff,
its movement check means little and build sheets per stud are absurd â€” all still true. It is
here anyway, and for a different job than the furniture: it answers "how big does this get?"
with seven hundred and fifty parts that still open and spin, and it answers "is this only for
woodworking?" by being mostly concrete, drywall, glass and asphalt. Keep it pointed at that.
The specialization in Direction stands: nothing in the app was bent to suit a building.

## 8. Importing
Done: SketchUp 2021+ `.skp` (geometry, components, groups, materials, tags and tag folders, hidden
tags, hidden objects on a "Hidden in SketchUp" tag, guide lines and construction lines, hidden and
softened edges, dimensions and text attached to geometry, lumber told from boards by the parts'
sizes); checked against 34 real files. OBJ with its MTL colors (#25): a group per object, materials
matched to the library by name, coplanar triangles' seams hidden, read in the drawing's units unless
WoodSketch wrote the file. DXF drawings in (File > Import CAD Drawing): the linework a plan is
made of -- lines, polylines of both kinds with the bulges on their segments read as the arcs they
are, arcs and circles -- and `3DFACE` for a 3D model, drawn in through the Line tool's own
machinery so a closed outline arrives as a face that can be pushed into a part, a group and a tag
per layer, read in the units `$INSUNITS` names and the app's own where it names none; and the
symbols a plan repeats, a block becoming a component and each `INSERT` of it one placement of that
component, turned, scaled and laid out in rows and columns the way the plan has it, nested blocks
and all, which is what takes an architectural plan from arriving as its walls to arriving whole. A photo or a
plan as a reference image to build over (File > Import Reference Image): put down by its two
corners as it arrives, SketchUp's way, holding the picture's own proportions unless Shift says
otherwise and taking a typed width with the height following, so a plan whose size is known
arrives at that size with nothing left to scale; drawn as a picture over its own rectangle, so it
picks, snaps, scales, tags, hides and locks like any group, and is left out of the cut list, the
movement check and the build sheets.
1. [2] `SPLINE` and `ELLIPSE` as the segments they are, the way `ARC` and `CIRCLE` already come in.
2. [3] A CAD dimension that measures along its own angle rather than between its two points (a
   rotated `DIMENSION` drawn across a diagonal), an angular, radial or diameter dimension, and a
   dimension carrying text somebody typed over the measurement. All four are counted and named
   now rather than arriving wrong. A mark that says a number nobody is measuring is a different
   kind of thing from `Guide::Dimension`, which is measured where it stands on purpose, so this
   wants that kind to exist first and is not a DXF job.
3. [2] Lumber told by size only moves parts painted as a whole; a part painted face by face stays
   with the boards (and 1x lumber, 3/4" thick, always reads as boards).
4. [3] Painted wood parts (a material named like `[Color_009]`) come in as Other; materials are
   sorted into wood, sheet goods and Other by name only, and their stock may need setting.
5. [3] A sample saved by SketchUp 2021 or 2022 (only 2023-2026 files tested so far).
6. [3] SketchUp smooth edges shade smooth (soft and hidden edges aren't drawn now; faces are shaded
   flat).
7. [5] SketchUp back-face materials and transparency.
8. [2] SketchUp guide points (not found in the sample files yet).
9. [21] COLLADA (.dae) import: groups, components, names and materials. Most 3D programs and
   SketchUp (including the free SketchUp Make 2017) export it, so it's also a way in for
   SketchUp 2020 and older.
10. [8] SketchUp scenes and cameras.
11. [3] SketchUp dimension and text details: custom dimension text, screen text (pinned to the view),
    angular and radial dimensions, and attachment types other than a vertex (2) or a point (12) are
    taken from their stored point.
12. [8] SketchUp images (`1390` > `1f40`) read in as reference images (there is somewhere to put
    one now).
13. [13] SketchUp textures (needs textured materials).
14. [40] SketchUp 2020 and older (a different format; refused with a message now: open and save
    them in SketchUp 2021+ first, or use DAE).
15. [100] Saving back to `.skp`.
16. [3] A group with faces of its own and groups inside (a SketchUp bed or bench drawn that way) reads
    back as a recipe part plus a group around it and its contents, so the cut list measures its
    faces alone instead of the whole group; recipe parts that hold other parts would keep it.
17. [3] OBJ objects named by their place in the drawing (`Table/Leg#2`, as WoodSketch exports them)
    come in as one level of groups, not nested ones.
18. [2] A SketchUp object locked there comes in unlocked. Which flag bit it is isn't known from
    the files read so far, and the clean-room rule means it is worked out from files or not at
    all -- a guessed bit would lock things at random.
19. [2] A DXF symbol written against a flipped axis (an insert's own 210/220/230) comes in the
    right way round rather than mirrored. Doing it properly means DXF's arbitrary-axis algorithm,
    and every plan drawn the usual way up is unaffected, so it waits for a file that needs it.
20. [2] Layers named inside a DXF block aren't kept: a block's contents are one group, tagged with
    the layer the insert is on. That is AutoCAD's own rule for anything drawn on layer 0 in a
    block and wrong for anything drawn on a layer of its own, which would want a group per layer
    inside the component the way the top level already has one.

## 9. Cut list and materials
Done: a part is measured by its faces (`Model::face_bounds`), so a setting-out line or an
imported wireframe through a board is no part of the thickness anybody buys -- one imported
window read 150 mm where its faces were 80.
1. [2] Warn when a part is thinner than the thinnest stock (it comes from it, silently, now).
2. [3] Drawings saved before 5/4 and 6x lumber sizes keep their old size lists (add the sizes in
   the Materials panel, or re-add from the library); offer to update them.
3. [3] Length, width and thickness oversize allowances per material.
4. [5] Glue-ups: mix a wide and a narrow board (strips are equal now); set the 1/4" jointing
   allowance and 1" trim.
5. [8] Several sheet sizes per material to choose from (one now; US defaults).
6. [8] Labels or stickers per part.
7. [8] Cost estimates: price per board foot or sheet, density, a total.
8. [8] Use my leftover pieces first; offcut reuse across materials.
9. [8] Face-glued thick parts (a laminated leg); edge-glued panels only now.
10. [3] Paint Bucket: Shift replaces a material everywhere.
11. [8] Front and back faces painted separately (paint shows on both sides now).
12. [8] Folders in the Materials panel, made by hand. Grouping by type and a box to filter with
    went in first (0.1.93), and may be enough on its own: the types are the ones the cut list
    already sorts by, so they need no keeping up and they are right on drawings that already
    exist. What folders would add is groups of somebody's own naming -- "Deck boards",
    "Framing" -- which tags have and materials don't. The cost is that a folder cannot be a
    `Material` the way a folder is a `Tag`: a material goes into cut lists, build sheets,
    recipes, the file and name matching, so this needs its own list on the `Scene`, a `folder`
    on `Material`, an upgrade for older drawings, and recipe and MCP support so an agent-built
    drawing keeps them. Asked for when a deck drawing's list got long; see whether the grouping
    settled it before paying for the file format.
13. [13] Random-width hardwood (one board width per material is assumed now).
14. [13] Offcuts inventory.
15. [13] Edge banding and veneer (material types and in the cut list).
16. [13] Material collections like SketchUp's: save materials into named collections, browse them
    across drawings, import and export them (the library is built in and fixed now).
17. [13] A PDF written directly (the cut sheet is a web page printed from the browser now).
18. [21] Textures: wood grain shown in the wood (color only now; grain shows as an arrow).
    SketchUp's own textures (8.11), texture positioning and textures in exports (17.4) all wait on it.
19. [21] Packing that's closer to optimal (heuristic now: several orders and rules, best kept).

## 10. Wood movement
Done: Wood Handbook coefficients per species and cut, a moisture swing setting, movement per part,
warnings where touching parts fight it (Cut List window); panels in grooves float and parts can be
"Free to move" (listed as allowed for); View > Wood Movement draws arrows on the parts;
"Moves like" a species for custom woods, and woods without data are named.
1. [5] Check a floating panel's grooves leave it room: groove depth against half its movement
   each side (a panel can float yet still bind or fall out of a shallow groove).
2. [3] "Free to move" is for the whole part; let each meeting choose (a top glued at
   its middle and buttoned at its ends, a breadboard end pinned at the middle only).
3. [2] Remember View > Wood Movement between runs.
4. [5] Movement in thickness and along the grain.
5. [8] Parts at an angle (only parts square to the axes are checked or get arrows).

## 11. Edge profiles
Done: roundover, chamfer, cove, ogee, around a face (mitered corners) or along a length.
1. [5] Bead and other bits.
2. [8] Click edges in the model to pick them (named by direction in the panel now).
3. [8] Edges around a face and along the length on one board.
4. [13] Change a profile later (it's listed, not yet parametric).
5. [21] Profile a board that already has joints or other cuts (profile first for now).
6. [21] Curved and angled edges.

## 12. Parts and boards
1. [3] Choose which side of the line a lumber board's width goes (always to the left of the drag).
2. [3] Pick stock straight from the Materials panel.
3. [5] Tab cycles a board's faces against a surface.

## 13. Modeling tools
Done: Polygon (Ctrl: to a side or a corner), Protractor (angled guide lines), Push/Pull with Ctrl
(keeps the face), Offset repeats on a double-click, `[x,y,z]` typed before the first click (Line,
Rectangle), Walk (mouse looks, W A S D walk), retyping a line's length, Rectangle's square and golden
hints, arrow keys facing a circle along an axis, new guides showing hidden guides. Dimensions
and Text tools (kept with the guides: saved, moved, copied, erased; drawn over the view). Notes
edited in Entity Info (double-click one), an edge dimensioned in one click, View > Dimensions and
View > Text, `[x,y,z]` starts for Move, Tape, Circle and Arc, Walk's eye height, E / Q, speed and walls.
Faces closed from loose lines face like the faces they meet, guide lines snap where they pass
through faces, Offset snaps its distance to points, Tape Measure resizes the model to a typed
length, Shift switches Scale between even and stretched, and Move hides rotation grips on faces
too small on screen. Off a face, Rotate and Protractor lie in the red, green or blue plane seen most
squarely (through the edge under the cursor). Center Arc, 3-Point Arc and Pie. Rectangle's far corner lines up with points passed over;
Arc's end infers like a line; Rotated Rectangle (any angle); sticky snapping (the last point holds
until another is clearly closer). Inference and snapping is finished: directions stick too, and a
circle or polygon's rim goes through a point passed over. 3D Text (Tools > 3D Text): the words,
a height, a thickness and how they line up, built as real geometry and carried to where you
click, in the one face the app ships with. The Axes tool (Tools > Axes): three clicks move and
turn the drawing's own red, green and blue, which every inference, arrow-key lock and typed
`x,y,z` is read against; saved with the drawing, and Reset Axes puts them back.

### Tools
1. [2] Notes: a text size, and leader-less text pinned to the screen (SketchUp's screen text).
2. [5] Walk: following the floor (steps up stairs, falls off ledges); it keeps its height now.
3. [3] 3D Text: lay the letters on the face under the cursor, the way SketchUp's does, instead of
   flat on the ground to be turned afterwards; and leave them unfilled (outlines alone), which
   needs a way to draw a closed loop without a face forming in it.
### Circles and arcs
5. [5] Arc: tangent inference.
6. [8] Soften/Smooth per edge, and smooth shading (soft edges are worked out when drawing now,
    facets are shaded flat).
7. [13] Curves as one entity (a circle is 24 edges now; SketchUp selects it with one click and
    shows its radius and sides).

### Offset, Tape Measure, Scale, Rotate
8. [3] Offset: rounded outward corners (always mitered now).
9. [5] Offset holes too (only a face's outer outline now).
10. [5] Offset a selection of connected edges (only faces now).
11. [1] Tape Measure resize: ask first, as SketchUp does (it's one undo step now).
12. [3] Scale grips as green boxes, hiding the ones facing away (red crosses now).
13. [3] Scale: dragging a grip through the far side to mirror, and typing a negative factor
    (both refused; Edit > Flip Along mirrors from the menu, and `mirroring` does the geometry).
14. [8] Scale: a rotated group among several scaled together gets sheared (they use the
    red/green/blue axes), and the cut list measures it only approximately.

### Geometry
15. [5] Collinear leftovers: other merges (pulling part of a top up flush with a side) can still
    leave a corner on a straight edge (erasing a seam heals them).
16. [8] Coplanar faces sharing an edge merge on their own (boards glued end to end keep a seam).
17. [8] Move folds a face that would bend (adds a diagonal, as SketchUp does); refused now.
18. [21] Auto-joining: moved or copied geometry welds to geometry it lands on (also pasted loose
    geometry). Fine while boards should stay separate.

### Solid tools
19. [13] Solid Tools for groups: subtract, union, intersect, trim (`doc::solid` subtracts rods for
    joinery now; it would take any closed solid).

## 14. Groups, components and tags
Done: tags on groups and components, folders of tags, hidden tags dropped out of the drawing
altogether, the Outliner, and selecting everything that carries a tag -- from the Tags panel's own
menu or the drawing's right-click menu, Untagged included, so what you tagged as rafters comes back
as one selection. Hiding one object on its own (Edit > Hide, Unhide, Unhide All), ghosted by
View > Hidden Objects and unhideable from its greyed Outliner row. Locking one (Edit > Lock):
still seen and snapped to, not moved, opened, deleted or edited, red when selected. Purge Unused
and the drawing's counts (Window > Model Info). Invert Selection and SketchUp's whole Select
submenu -- All Connected, Bounding Edges, Connected Faces, All with same Material -- each growing
the selection rather than replacing it; everything painted with one material also selects from a
row of the Materials panel, as a tag's things do from the Tags panel.
1. [1] Opening one copy of a shared group gives it its own definition; make that an undo step by itself.
2. [2] Hidden groups can be selected in the Outliner (listed, dimmed, now).
3. [3] Rename in the Outliner (Entity Info renames now).
4. [3] Selected groups drawn with a blue bounding box like SketchUp (tinted now).
5. [3] An active tag that new groups get automatically.
6. [5] Tag colors and "color by tag"; dashed tag lines.
7. [8] Drag to re-parent in the Outliner (#40, the second person to ask; Cut and Paste in
   Place is the way there now, and the guide says so).
8. [8] Move stretching reaches into groups from outside (Move moves the whole group now).
9. [3] Copy and paste: guides are copied too.
10. [3] Duplicate repeats (always 2" to the right now; Move with Ctrl and `3x` does arrays).
11. [8] Copy to the system clipboard, so a paste reaches a second WoodSketch or another app (the
    clipboard only gets a note now).
12. [13] Component browser (copy and paste or Move with Ctrl place more instances now).
13. [2] Hide a loose face or edge, not only a whole group (SketchUp's Hide takes either, and its
    View > Hidden Geometry is the toggle for that kind, separate from Hidden Objects). Whole
    objects are what hiding is for here, so this waits until somebody wants it.
14. [3] A group's tag says nothing about the tags of the parts inside it, so a copy whose outer
    tag was changed is still put away by the original's (#45: a 2x6 wall copied, made unique and
    retagged "left wall" went whenever "right wall" was switched off, because the studs inside
    kept the tag they were copied with). The behaviour is right, and SketchUp's: `Scene::is_visible`
    asks each instance about its own tag, which is the whole reason a tag reaches inside a group
    at all, and `explode` keeps those tags on purpose (`..*nested`). What is missing is anywhere
    to find it out. The drawing looks correct, the Outliner says nothing, and the only way through
    it is to be told by somebody who has met it before, which is what happened here. Entity Info's
    tag row saying when the parts inside carry tags of their own, with a way to clear them, is the
    small version of the answer; "tag the group and leave its contents untagged" is the advice
    every SketchUp user is handed eventually, and the app is in a position to simply say it.

## 15. UI
Done: View > Theme (Light, Dark, Follow System), remembered; the viewport's sky and overlays follow it.
Done: translations (`crates/i18n`, Fluent, View > Language, `docs/TRANSLATING.md`) â€” all of
`ui-egui` and all of `tools`, 793 keys, the tools' own names among them. Nothing a woodworker
reads is hard coded any more.
Done: decimal commas (`38,5`), with a semicolon to separate several lengths (`5,5';6'`), asked
for on #10.
Done: the rest of SketchUp's Camera menu -- Zoom Window, Previous and Next view, Field of View
(an angle or a lens), Position Camera and Look Around.
1. [3] Material, species and template names are still English, and should stay that way until
   there is somewhere to put a translation that isn't the name itself: they are written into the
   drawing, matched to the library by name and named by recipes, so translating the stored name
   would be a file-format change. A display name beside the stored one is the shape of the work.
2. [2] Eraser: erase a face by itself (select it and press Delete now).
3. [3] Standard views: Back, Left, Bottom; a Parallel Projection toggle.
4. [3] Units: centimeters and decimal inches (inches, feet and inches, and millimeters now).
5. [2] Joint descriptions follow the units (they keep the ones they were made in). Units saved
   with the drawing is 7.1.
6. [3] Sky and ground colors of your own (light and dark presets now).
7. [5] Eraser: Shift hides, Ctrl softens/smooths.
8. [5] Right-click menu: Hide, Entity Info, Intersect Faces and per-tool menus.
9. [5] Per-tool cursors (the system arrow now).
10. [5] File dialogs that don't block the window (rfd's synchronous API).
11. [8] Tab moves between widgets (focus never stays on buttons now, so shortcuts and
    Space/Enter aren't swallowed).
12. [21] Components, Styles and Scenes panels.
13. [21] Movable, customizable toolbars; tray panels reordered and undocked.
14. [3] Updating reopens the drawing only if it has a file: a never-saved drawing (or a `.skp`
    opened and not saved) isn't brought back after the restart (carry it over through autosave).
15. [8] Our own toolbar icons, drawn for WoodSketch with the second color only where it matters
    (Move's arrows, a line's end points, as SketchUp's are): Phosphor's are two-toned by
    filling the whole shape now. Panel buttons and menus are still one color.

16. [2] The Sizes panel writes a parametric component's numbers with `format_length`, and a
    parameter that is used as a count comes out as a length: three shelves read as `3"`, or
    `76.2 mm` in a millimeter drawing, and typing `3` back there is three millimeters. A recipe
    already knows the difference where the number is *used* (`recipe.rs`'s `joint` evaluates a
    count without units), but the panel is a box per parameter and nothing on a `Length` says
    which it is. Found while fixing the same fault in the Joinery panel (#43), where the fields
    are named and the kinds could simply be listed; this one needs the parameter to carry its
    kind, or the panel to read it from where the recipe spends it.
17. [5] The sizes written on a joint (`Joint::detail`, the `1/4" deep` after a dado on a
    build sheet) are still English wherever the sheets are read. They are written into the drawing
    when the joint is cut rather than when the sheet is printed, so there is nothing to translate
    at the point they are read: the work is to store what was cut and write the words at printing,
    with a fall-back for every drawing that already holds a sentence.
## 16. Rendering and performance
At 1500 boards (12,900 faces): hover 1-3 ms, click 9 ms, selection highlight 2 ms, an edit 14-17
ms. A 729,000-face SketchUp deck: opens in 0.3 s, first frame 0.06 s, a frame after an edit 0.03 s.
Measured with `tests/perf.rs` (`cargo test --release -p woodsketch-ui-egui --test perf --
--ignored --nocapture`, `PERF_BOARDS=1500` for a big drawing).
1. [3] No hover pre-selection highlight in Select.
2. [3] Copies scaled unevenly are shaded with slightly off normals.
3. [5] Edges thicker than 1px.
4. [5] Tool previews and highlights depth-tested (drawn on top, x-ray, now).
6. [5] Selecting a huge group builds its highlight face by face.
7. [5] Vertex dedupe (`add_vertex`) and edge lookup are linear scans per call (file import
   avoids them).
8. [13] A spatial index (BVH) for picking (every face's plane and box is tested now, cached per model).
9. [21] Each edit clones the scene for undo and re-flattens the whole view for picking (about
   0.1 s on the deck); sharing unchanged definitions and per-definition caches would cut both.
10. [3] The selection tint is built on the CPU from the flattened view, a second copy of the
    geometry the GPU places; it's drawn unbiased so it doesn't z-fight (0.1.22). Draw it from the
    placed mesh instead (the selected placements again, tinted), so the two always match.
11. [3] The viewport image is rendered to an sRGB target but egui shows its linear values as they
    are, so material colors look darker in the drawing than their swatches (the dark sky is given
    in shown values to match). Convert once, so a material looks the color you picked.

## 17. Export
Done: OBJ (+ MTL colors) and ASCII STL, inches or millimeters; DXF and SVG of each part flat for CNC
(outline, through holes, pockets by depth from the face and the back; square parts laid on the side
that shows the most).
1. [3] Export the selection only.
2. [3] Each part as its own STL file.
3. [8] glTF.
4. [8] Textures in exports (needs textured materials).
5. [13] DAE.
6. [3] Each part as its own DXF or SVG file (all parts one above the other in one file now).
7. [5] Parts nested onto sheets in the DXF / SVG (one above the other now; CAM programs nest).
8. [3] Round holes as circles in the DXF, for drilling (polylines of their sides now).
9. [8] A part's edges and ends in the flat drawing (cuts there, like a mortise in a leg's side, and
   angled cuts like pocket holes and dovetail pins are listed as not drawn).

## 18. Later
1. [100] A community model library (a separate service: accounts, moderation, licensing; 3D
   Warehouse's terms forbid aggregating its models).

## Not planned
- Reading DWG. It is the same request as DXF and a different job: the format is undocumented, and
  every open reader of it (GNU LibreDWG, GPL-3+; libdxfrw, GPL-2+) carries a licence WoodSketch
  cannot link against while it ships under MIT or Apache-2.0 -- `THIRD-PARTY-NOTICES.md` takes the
  permissive option wherever a package offers a choice, and nothing GPL ships. SketchUp Pro reads
  DWG by licensing a commercial SDK. Every CAD program writes DXF, so the way in is to save the
  file as one, and `Files::read_dwg` refuses a `.dwg` saying exactly that rather than opening it
  to nothing. The one thing that would change this is a permissively licensed reader existing.
- Clamping notes and dry-fit steps in the assembly pages: basic practice every woodworker knows.
- Follow Me (sweeping a profile along a path): edge profiles cover woodworking's cases. [21]
- Section Plane (slicing the model to see inside): build sheets and hidden lines show joinery;
  the one to revisit if seeing joints inside an assembly is wanted. [21]

## Deliberate differences from SketchUp (not planned)
- Feet and inches shows the plain inches beside it in the Measurements box, `10' 3" (123")`, where
  a single length is what's on show. SketchUp's Units panel makes you pick one format and live
  without the other, and a shop wants both: a piece is read in feet and a fence is set in inches.
  Only a single length, since a pair or an angle has no room for it.
- A length under a foot is written as plain inches in feet-and-inches, so a board's thickness is
  `3/4"` rather than `0' 3/4"`; and ten feet and a quarter inch is always `10' 0 1/4"`, never
  `10' 1/4"`, which reads as ten and a quarter feet. SketchUp has a Force Display of 0" setting for
  that second one, which says it hit the same ambiguity; here there is nothing to set.
- Starting Line, Rectangle, Circle, Arc, Push/Pull or Offset on a closed group's face opens the
  group, so the work goes into the board. (Paint still paints the whole group.)
- Paint Bucket paints the whole object; Ctrl paints one face.
- Where on the earth the drawing stands is in the Shadows panel, where SketchUp keeps it in Model
  Info > Geo-location. The latitude decides how high the sun ever gets, so a midsummer noon in
  Oslo is nothing like one in Lisbon, and hiding that in another window leaves somebody dragging
  the time slider wondering why their drawing's noon is wrong. There is no map and no address
  lookup either: that would want a tile server, a network call and somebody's whereabouts sent to
  it, for two numbers that can be typed.
- "Use sun for shading" starts off, where SketchUp has it on. On by default it would change how
  every drawing made before shadows existed looks, the moment the version arrived and without
  anybody asking. Switching shadows on switches it on too, so nobody has to find it.
- No "From edges": a bare edge throwing a shadow of its own. Every edge in a woodworking drawing
  belongs to a face that is already casting one, and the option exists in SketchUp for models
  built out of lines.
- The Shadows panel has no year, as SketchUp's hasn't. The sun's place on a given date moves by
  under a quarter of a degree across a leap cycle, which is less than the width of the sun, so a
  year would be a control nobody could see the effect of.
- A reference image being placed is an outline and its live dimensions, where SketchUp draws the
  picture itself under the pointer. The viewport's scene is built from the drawing and kept until
  the drawing changes, so showing a picture that is not in the drawing yet would want a preview
  path of its own through the renderer, and rebuilt every frame of the drag -- for a rectangle
  and two numbers, which is what sizing it actually needs. Every other tool here previews with an
  outline too (Rectangle, Circle, Scale), so it is also what the app does everywhere else.
- Placing a reference image puts the Rectangle tool in hand, and the toolbar says so, because
  placing one *is* drawing a rectangle: the same snapping, inference, typed size and
  press-drag-release. The status bar names the picture, which is the line people read.
- A picture already put down isn't resized by typing again, the way the rectangle just drawn is.
  Retyping redraws the rectangle, and a picture is scaled the way everything else in the drawing
  is -- with Scale and a typed dimension, which is what a photograph needs anyway.
- Faces drawn on the ground face up, where SketchUp shows the blue back face.
- Only groups and components can be tagged; loose geometry is always Untagged.
- Toggling a tag's visibility is an undo step (SketchUp does the same).
- Which tag folders are folded is saved with the drawing, so the tree is the shape it was left in.
  SketchUp opens every folder collapsed each time and its own users ask for a way to stop it
  (forums.sketchup.com/t/open-all-files-with-tag-folders-expanded/211715). Folding is not an edit,
  so it leaves no undo step and no unsaved-changes mark, the way the camera doesn't.
- `Select All Tagged` with Shift adds to the selection instead of replacing it, so several tags can
  be gathered one at a time. SketchUp's panel multi-selects tags but nothing published says what
  Select All Tagged then does, so this follows the Shift that already adds in the drawing.
- A pasted piece is held by a corner of the geometry itself, where SketchUp holds it by a corner
  of the bounding box -- which for anything not square to the axes is a point in mid-air beside
  the piece, as SketchUp's own users ask about. Still always the same corner, as SketchUp's is:
  which corner is in hand is deliberately not a choice, since a grab point you have to look up is
  no better than one you cannot see.
- `Select All with Same Tag` sits in the drawing's right-click menu itself, where SketchUp keeps
  its `All on same Layer` inside the `Select` submenu with the rest. Ours was there before the
  submenu existed and is where hands have learnt it; it is one line to move if the extra click is
  worth the tidier menu.
- `select`, which is what a program has instead of a selection (`woodsketch-cli select`, the MCP
  tool), reaches the whole drawing at any depth, where the app's Select holds one container's
  things like SketchUp's does. There is no container open to scope it to, and the shortfall the
  window has to report -- "more is inside groups" -- is not one a program need have. Bounding
  Edges, Connected Faces and All Connected have no `select` of their own: a recipe's drawing is
  parts, each a group, so there is no loose geometry out there for them to walk.
- Rotate grips also appear around loose connected geometry (SketchUp shows them only on groups
  and components). Kept since it helps; revisit if it gets in the way.

## Testing and infra
- Two full test runs once died without a failing assertion, likely a GPU driver crash with
  several wgpu devices at once. UI tests now take turns on the GPU; watch for recurrences.
- **A release can't be cut when GitHub has no Apple Silicon runner to give**, which from late
  November 2026 is often. The job is never assigned a machine at all (`The job was not acquired
  by Runner of type hosted`, with GitHub's own annotation blaming macOS arm64 capacity), sits for
  15 minutes and is cancelled with no steps run; `release` then needs all six channels and is
  skipped, so nothing ships. 0.2.13 took four attempts over two hours, the other five channels
  rebuilding nothing each time. Nothing here can fix it and nothing can be bought: larger runners
  are organizations on Team or Enterprise Cloud only, and the macOS concurrency cap is 5 on both
  Free and Pro, so a personal account has no lever. Re-running only the failed job is free and
  keeps the good artifacts, and waiting an hour or two is what worked. The answer if it keeps
  happening is a self-hosted runner on an **Apple Silicon** Mac. Intel will not do, and not just
  for want of a smoke test: `scripts/make-mcpb.py` starts the very binary it is packing to read
  its tool list out of it, and Rosetta only translates x86-64 to arm64, so an Apple Silicon mac
  builds both channels (which is how `osx-x64` is built today) while an Intel one cannot run the
  arm64 binary at all and dies at the bundle step. Generating the arm64 manifest from the x64
  binary would let an Intel Mac do it, both being the same commit, but that trades away the
  guarantee that the manifest describes the binary shipping, which is the whole reason the step
  reads it from the package. The move needs two changes here:
  **(a)** [1] point the `osx-arm64` matrix entry at `[self-hosted, macOS, ARM64,
  woodsketch-release]`. A custom label, because this repository is public and a fork's pull
  request must never reach that machine: `release.yml` is tag-triggered and safe, `ci.yml` runs on
  pull requests and is not, so CI stays on hosted runners.
  **(b)** [1] restore the keychain search list after signing. `Prepare macOS signing` calls
  `security list-keychains -d user -s "$keychain" ...` and never puts it back, which is harmless
  on a runner that is destroyed afterwards and wrong on a machine somebody owns: every release
  would leave another dead reference to a deleted temporary keychain. Read it first and restore it
  at the end of the job, whatever the job did. Worth fixing before any self-hosted Mac signs a
  release, not after.
