# What's new in WoodSketch

Each version's notes, newest first. The release workflow puts a version's section into its
GitHub release; keep a `## <version>` heading for every release.

Write them short. One line per change, a sentence or two at most: what changed, from the
reader's side. Nobody reading a release note wants the cause, the code or the reasoning --
that belongs in the commit message, which is where it already is.

Start every note with a lead in `**bold**`, then ` - `, then the detail: the lead is one plain
sentence saying what the thing is, so the list can be read by its leads alone and the detail
only where someone wants it. It carries no full stop of its own, since the hyphen is the break,
and it is short enough to take in at a glance (70 characters is the limit a test holds it to).
What's New shows the lead in the strong colour, GitHub shows it in bold.

## 0.2.24

- **Crash reports keep the words they were written with** - a reporter whose name is short, `ed`, had it taken out of every ordinary word that contained it, so their report arrived titled "WoodSketch stopp[user] without saying why" (#68)
- **A graphics fault says what the card actually reported** - taking paths out of a report counted every backslash as one, so a driver message written with `\n` in it arrived as three `[path]`s and nothing else (#71)
- **A stop with no place in the code stops promising one** - those reports ended with a bare "at" and nothing after it
- **The assistant connection says why it dropped** - the MCP server writes the reason to the log your assistant keeps, where before it vanished without a word and left nothing to read
- **Connecting Claude by hand works as the guide prints it** - the one-line Claude Code command had an em dash where it needed two hyphens, so it could not run, and the example path now reads as the placeholder it is

## 0.2.23

- **Closing the window no longer crashes on a Mac with a Touch Bar** - the fault was in a library WoodSketch draws with, and moving to egui 0.38 picks up the fix (#67, found and tested by a contributor who also supplied the repro)
- **The panels read out to a screen reader** - every drop-down and text field in the tray and the windows now says what it is, where before a reader announced an unnamed box
- **A groove crosses a hole instead of stopping at it** - a cut whose middle fell in a hole was taken as having no surface to open onto, so it came in from the side: the wood beyond the hole stayed, and the joint was recorded as a notch as deep as the board is wide (#64, reported with the steps and the cause)
- **A half lap needs the parts to cross right through each other** - two boards overlapping part way were each given a slot buried in the wood that nothing can be assembled from. The Joinery panel had always refused such a pair and a recipe now refuses it too, saying why (#66)
- **Two Templates drop-downs no longer share one id** - with a door selected, its Sizes panel and the Templates panel both drew a Joints picker and egui could not tell them apart

## 0.2.22

- **The shop sheets speak your language** - the cut sheet, the build sheets, the assembly pages and the wood movement check are written in the language the app is set to, so the pages you print and take to the bench read like the rest of the app
- **Print the sheets in a language from the command line** - `woodsketch-cli cutsheet drawing.woodsketch --language pt-PT -o sheet.html`, for anyone writing shop paperwork from a script
- **The panels name joints and materials in your language too** - Joinery, Materials, Edge Profile and Entity Info were still naming joints, material types, edge profiles and how a board was sawn in English

## 0.2.21
- **A build sheet says which way round it is drawn** - two sides drawn as their own parts share one page, and it now says which readings reverse for the other, so an assembly step about it no longer looks like it disagrees
- **A reference image arrives the size it really is** - put a photo or a plan down by its two corners, or click one corner and type the width, instead of taking what you are given and scaling it afterwards
- **A line drawn through a board is no part of its thickness** - the cut list measures a part by its faces, so setting-out lines and an imported wireframe no longer have you buying thicker stock than the wood
- **An assistant's edit keeps the lines that aren't wood** - setting-out lines and an imported model's wireframe are carried through a rebuild, on the part or the group they are in

## 0.2.20
- **The sun throws shadows across the drawing** - View > Shadows, with the time, the date and where on the earth the piece stands in the new Shadows panel
- **A piece opens in the light it was left in** - the sun's time, date and place are saved with the drawing
- **A CAD plan brings its dimensions and its text with it** - they arrive as notes and marks on the layers they were drawn on, and a dimension still measures where it stands

## 0.2.19

- **An assistant's edit keeps your stock sizes and saw kerf** - you can set the sizes your yard sells in a recipe or ask your assistant to set them. A cut list set up for 12 mm plywood still uses it after an edit.
- **An assistant's edit leaves your drawing in its own units** - a drawing in millimeters, or in feet and inches, came back in plain inches after an assistant changed it.

## 0.2.18

- **A crash report says whether the computer itself stayed on** - a run that stops without a word is told from somebody shutting down by asking the machine how long it has been up, so a quiet stop on a machine that never went off now moves the app onto another way of drawing (#44)

## 0.2.17

- **A hidden edge stays hidden when a line splits it** - a line drawn across a hidden or softened
  edge, such as the seam an imported SketchUp or OBJ model keeps out of sight, brought both halves
  back as drawn lines.
- **The Start page imports OBJ models too** - its Import card takes an .obj as well as a
  SketchUp model, so it no longer means going through File > Import OBJ Model.

## 0.2.16

- **Joints can be made in a millimeter drawing again** - the Joinery panel would not take the sizes it had suggested itself, because a size it had to round to write, like a 3/8" dowel shown as ~ 9.5 mm, was not a size it would read back, which left the button greyed out; and a count of dowels or dovetails was read as a length, so two dowels were two millimeters and rounded away to none (#43).
- **Lengths can read in feet and inches** - View > Units offers it beside inches and millimeters, so a drawing's lengths are written like 10' 3" instead of 123". A length under a foot stays plain inches, so a board is still 3/4" thick and not 0' 3/4", and where the Measurements box is showing a single length it says the inches too, as 10' 3" (123"), since a piece is read in feet and a fence is set in inches.
- **A CAD plan's doors, windows and fixtures come in with it** - Import CAD Drawing reads the blocks a .dxf keeps its repeated symbols in: each block becomes a component and each place it was put becomes one of it, turned and sized the way the plan has it, so a plan that used to arrive as its walls and little else now arrives whole.

## 0.2.15

- **CAD plans and shop drawings open in WoodSketch** - File > Import CAD Drawing reads a .dxf into
  the drawing you have: a group and a tag for each layer, and closed outlines as faces, so a room's
  plan can be pushed straight into its walls. Save a .dwg as .dxf first.

## 0.2.14

- **The app now moves off graphics that stop it seconds after opening** - a driver that took the
  app down without a word left it on the same graphics, so it went the same way on every launch.
  A stop later in a session is still left alone, since that is what switching off looks like.

## 0.2.13

- **A graphics crash now moves the app onto another way of drawing** - a card that took the app
  down without complaining first was not counted, so the same machine met the same crash on
  every launch.
- **The Claude Code plugin is a skill rather than a server** - it teaches Claude to drive
  woodsketch-cli directly, so there is nothing to launch and nothing to go wrong on a machine
  with no shell. The MCP server is unchanged: one line of configuration, or one click from the
  .mcpb bundle on any release.

## 0.2.12

- **Claude Desktop installs the assistant connection in one click** - every release now carries
  an MCP bundle per platform, so there is no JSON file to find and hand-edit.
- **Claude Code installs it in one line** - `/plugin install woodsketch --marketplace FMastro/woodsketch`.

## 0.2.11

- **A problem report says what the graphics card actually said** - the app keeps a log
  now, and a report carries the warnings and errors out of it instead of one bare headline.
- **A graphics backend that keeps failing is left alone** - a new version used to put every
  machine back on its first choice, so one with a broken driver met the same fault every release.
- **Tools given to an assistant now say whether they change anything** - so Claude can tell a
  render from a removal without reading the description.

## 0.2.10

- **A finely detailed model keeps its detail when an assistant edits it** - a part drawn much
  larger than it is shown was rounded off and lost faces; one imported deck lost 154 of them.
- **An imported model doesn't come back white when an assistant edits it** - paint laid on one
  face at a time is carried now, which on one deck is a million faces of it.
- **A painted group comes back painted** - it used to come back bare, and so did a copy of a
  painted part that you had left unpainted.
- **An assistant won't edit a drawing that wouldn't come back the same** - opening one builds
  its recipe and measures what comes out, and says what would go: paint on single faces, reach
  that goes missing, marks that wouldn't come back.
- **Something drawn and never grouped survives an assistant's edit** - loose faces and
  setting-out lines are carried now, and come back loose rather than as parts in your cut list.
- **Your setting-out survives an assistant's edit** - guides, dimensions and text notes are
  carried now, on the drawing, on a group and on a part, and they stay hidden if you hid them.

## 0.2.9

- **The Outliner has a box to search the tree** - type part of a name and what matches stays,
  with the groups it sits inside; they open while you search.
- **A flat figure in an imported drawing is no longer lost** - the 2D trees, cut-out people and
  screens a model arrives with survive being read back and built again.
- **A drawing that would lose its setting-out lines says so** - lines with no faces can't be
  written as a recipe, and an edit that would drop them is refused instead of made.

## 0.2.8

- **Building a drawing is hundreds of times faster** - an imported model of 886 parts took 37
  minutes to rebuild through an assistant's edit and now takes a second.
- **A recipe no longer repeats a shape that stands in several places** - the same seat in
  four places is written once, which took one recipe from 250 MB to 82.
- **An assistant can no longer quietly mangle an imported drawing** - editing one through the
  MCP server rebuilds it from a recipe, and where that would lose something the edit is refused
  with the reason instead of attempted.
- **A huge drawing's recipe no longer kills the connection** - past a
  megabyte it writes the recipe to a file you name instead of trying to say it.

## 0.2.6

- **Entity Info says what its two odd controls are for** - "Free to move" (was "Fastened so it
  can move") and "Give it sizes you can change" (was "Give it numbers of its own") now say when
  to use them and what changes afterwards.

## 0.2.5

- **Entity Info is laid out in groups** - the name, the tag and the material at the top, then
  what the part is made of, then how it is marked out. The tag used to be at the bottom.
- **A part no standard stock fits says why** - the warning beside Stock now explains itself on
  the panel instead of only on hover.

## 0.2.4

- **Tag folders stay the way you fold them** - a drawing opens with its tag tree the shape you
  left it in, whether or not you saved after folding.

## 0.2.3

- **The window opens at the size you left it** - and no longer maximizes itself on the way up,
  which is what the little jump on startup was.

## 0.2.2

- **The window no longer flashes before it opens** - it appeared blank, vanished and appeared
  again two or three times on startup. Now it appears once, drawn, and takes the screen.

## 0.2.1

- **Build over a photo or a plan** - File > Import Reference Image brings a PNG or JPEG into the
  drawing, carried on the cursor like a paste. Scale it to a dimension you know and draw on top
  of it; it tags, hides and locks like any group, and is left out of the cut list.
- **Opening the app no longer flashes a window two or three times** - with an update waiting,
  every start applied it and relaunched itself before you saw anything. Updates now wait for
  "Restart to update" in the status bar, as they were meant to.
- **No black box over the drawing when a sheet opens** - printing the cut list or the build
  sheets flashed a console window on Windows on its way to the browser.

## 0.2.0

- **The Axes tool** - `Tools > Axes`: click the origin, then along red, then the side green is
  on, and every typed length and inference follows a part built at an angle instead of the
  world. Double-click to move them without turning them, `Tools > Reset Axes` to put them back.
  They are saved with the drawing.
- **3D Text** - `Tools > 3D Text`: type the words, a height and a thickness, and the letters
  arrive as real geometry carried on the cursor. Push them into a lid to carve a name, or leave
  them standing proud of a sign.
- **Zoom Window** - `Camera > Zoom Window`: drag a box and what was inside it fills the view.
- **Previous and Next views** - `Camera > Previous` goes back to the view before this one, and
  `Next` forward again -- the way back when a zoom lands somewhere nobody meant. The drawing is
  untouched; only where it is looked at from changes.
- **Field of View** - how wide the view is: drag up to narrow it, or type an angle (`60`) or a
  lens (`35mm`), as SketchUp's own box takes either.
- **Position Camera and Look Around** - click where to stand and the eye goes there at eye
  height, looking level; drag from that spot to aim it at something instead. Look Around then
  turns in place, the way a camera on a tripod does. Type an eye height for either.
- **The tape measure stays where you clicked** - starting a measurement on an edge used to drag
  its anchor along that edge as the cursor and the camera moved. It is pinned to the point you
  clicked, and the tape runs straight across the edge from there.
- **Recent drawings come off the list** - the ✕ in a card's corner on the Start page takes one
  off, for a drawing you have moved, finished with or would rather not be reminded of. The file
  itself is left alone.
- **Invert Selection** - `Edit > Invert Selection`, or `Ctrl+Shift+I` as in SketchUp: everything
  that isn't selected becomes the selection. The other half of selecting by tag.
- **The Select submenu** - right-click for `Bounding Edges` (the edges around the faces you have),
  `Connected Faces` (the faces touching the edges you have), `All Connected` (the whole shell) and
  `All with same Material`. Each adds to the selection rather than replacing it.
- **Select all the walnut** - right-click a material in the Materials panel to select everything
  painted with it, the way a tag's things come back from the Tags panel. Shift gathers two.
- **Agents can ask what is what** - `woodsketch-cli select --tag Rafters --material Walnut` and the
  MCP tool of the same name answer with the part names the other tools take.

## 0.1.99

- **Model Info** - `Window > Model Info` counts what the drawing is made of and has `Purge Unused`,
  which takes out components, materials and tags nothing is using. One undo step.
- **Push/Pull says why it won't go** - pushing a face past the other side of a piece would leave
  nothing, so it is refused with a sentence that names the way out instead of ignoring the click.
  Where stopping is a real landing, such as a pocket floor pushed back flush, the face stops there.
- **Shift gathers tags** - `Select All Tagged` with Shift held adds that tag to what is already
  selected, so several tags can be collected one at a time.
- **The tag tree keeps its shape** - which folders were folded is saved with the drawing, so
  reopening a file no longer collapses every folder.
- **Hide one group or component** - `Edit > Hide`, which turns into `Unhide` once what you picked
  is hidden, plus `Unhide All`. A hidden part is out of the cut list, the export, the build sheets
  and the movement check with it.
- **See what is hidden** - `View > Hidden Objects` draws hidden objects as ghosts you can click,
  and the Outliner lists one greyed with `Unhide` on its right-click menu.
- **The eye on a tag is a button again** - clicking and holding one started dragging the tag and
  put a floating name under the pointer, spelled downwards a letter a line.
- **Lock a group or component** - `Edit > Lock` keeps a finished carcass where it is while you
  fit something beside it. It can still be snapped to, but not moved, opened, deleted or edited;
  selecting it highlights it red, and the Outliner says `(locked)`.
- **A SketchUp object hidden on its own keeps its tag** - it used to be moved onto a made-up
  "Hidden in SketchUp" tag on import, which threw away the layer it was really on.

## 0.1.98

- **A pasted piece is held by one of its own corners** - always the same one, so it lines up with
  what is already in the drawing. It used to hang off the lowest corner of its bounding box, which
  for anything turned at an angle is a point in mid-air beside the piece.
- **Find a tag or material by typing instead of scrolling for it** - past a handful of either,
  Entity Info's pickers open with a box ready for you to type in, and Enter takes the first match.
- **Select everything with a tag** - right-click a tag in the Tags panel for Select All Tagged, or
  a selected part in the drawing for Select All with Same Tag, and every rafter or door carrying it
  comes back as one selection. Right-click Untagged to find what you have not tagged yet.

## 0.1.97

- **A crash with nothing to say now says more** - when WoodSketch stops without a word, the
  report carries what it was drawing with and how far it had got, which is what tells a graphics
  driver going down at startup from one that went an hour in.

## 0.1.96

- **Each drawing is looked at from where you left it** - the camera is saved with the drawing, so
  opening one puts the view back where it was, and moving around in one drawing no longer moves
  the view in another.

## 0.1.95

- **Import OBJ models** - File > Import OBJ Model adds an .obj to your drawing, a group per
  object, with the colors from its .mtl, standing up the way it was drawn (#25, contributed by
  @hanming5).

## 0.1.94

- **Every tag folder folds at once** - two buttons at the top of the Tags panel collapse or open
  all of them, for a drawing with more folders than fit on screen.

- **The Tags panel reads as a list again** - the pointer offered to pick a row up wherever it was
  over the panel, which on Windows looks like the four-way move cursor. It says so over a row's
  name now, where picking it up is what you'd mean.

- **A box to find a tag in** - the Tags panel gets the same filter the materials have, past half
  a dozen tags. A match keeps the folders it sits in, and they open while you type.

- **The filter looks like a search box** - a field of its own with a magnifier and a ✕ to clear
  it, rather than a bare line that read as the first row of the list.

- **Quitting on a Mac is no longer reported as a crash** - Cmd+Q ends the app somewhere the old
  goodbye never ran, so the next start offered to report a crash that hadn't happened.

## 0.1.93

- **Tags you can actually delete** - the tray's scroll bar was drawn over the buttons at the end
  of each row, so with enough tags to scroll, the ✕ beside one couldn't be clicked. Scroll bars
  now take a lane of their own.

- **A materials list you can find things in** - past half a dozen materials the panel sorts them
  under headings by type and gives you a box to filter by name.

## 0.1.92

- **A graphics crash moves the next start onto another backend** - a problem the card reports as
  the app is going down used to be lost, so the next start drew the same way and went the same
  way; it is now written down as it happens.

## 0.1.91

- **WoodSketch speaks Japanese** - the whole interface, contributed by @Comorun, with a Japanese
  font built in so it draws properly wherever it runs. View > Language.

## 0.1.90

- **Unsaved work is kept up to date** - a copy is written a few seconds after you stop making
  changes instead of every two minutes, so a crash or a power cut takes seconds of work with it
  rather than minutes.

## 0.1.89

- **A page for every tray panel** - the guide explains what each panel is for and what each
  of its controls does, with a picture of the panel itself; the `?` on a panel's header goes
  straight there, Tags and the Outliner included.

## 0.1.88

- **A User Guide** - woodsketch.net/help: the woodworking behind the app, a first project, a page
  for people coming from SketchUp, and reference for every tool, joint, profile, template and
  wood, with pictures.
- **The guide, from inside the app** - Help > User Guide opens it, F1 opens the page for the
  tool in hand, and a `?` on a tray panel opens that panel's page.
- **Pictures of a piece on its own** - `woodsketch-cli render` takes `--no-axes` to leave out
  the red, green and blue axes and `--fit 0.9` to fill the frame.

## 0.1.86

- **Windows hears about the file type at once** - The shell is told when the association is
  written or taken out, rather than answering from what it remembers until it next looks.

## 0.1.85

- **The Linux packages ask for what they need** - The .deb and .rpm now name the windowing and
  graphics libraries they load, so a lean install pulls them in instead of starting to nothing.

## 0.1.84

- **WoodSketch for Windows on Arm** - A build of its own for an Arm PC, signed like every other,
  instead of running the Intel one under emulation.

## 0.1.83

- **The keyboard comes back after a file dialog** - Opening or saving a drawing left the window
  without it on Windows, so tool shortcuts silently did nothing until you clicked in the window.
- **A drawing opens on Select** - Whatever tool was in hand before, a new or opened drawing comes
  up with the pointer rather than the Eraser.
- **A .deb and an .rpm for Linux** - Install from your own package manager, and drawings open on a
  double-click; the AppImage is still there for everyone else.
- **WoodSketch for Linux on Arm** - Its own build now, AppImage and packages alike, updating like
  any other.
- **Crash reports say where it happened** - On Windows they were going out with no calls listed at
  all, because the symbols that name them never reached the installed app.
- **A crash with nothing to say is reported too** - A graphics driver taking the app down, or
  running out of memory, used to leave nothing to send.

## 0.1.82

- **A Mac disk image to drag into Applications** - The familiar way to install on a Mac, beside
  the installer package that was already there.
- **Double-click a drawing to open it** - On Windows, `.woodsketch` files now open in WoodSketch,
  with the app's icon on them.
- **Updates download only what changed** - An update fetches the difference from the version you
  already have instead of the whole app again.
- **Every download has a checksum** - A `SHA256SUMS.txt` beside the installers, so you can check
  that what you downloaded is what was built.
- **An agent no longer loses a component's numbers** - Reading a drawing back as a recipe keeps
  its parametric components whole, so an edit made by an assistant rebuilds the piece instead of
  flattening it into plain parts (#9).
- **A new template goes where you click** - It follows the cursor until you put it down, the way a
  paste does, instead of landing a foot to the right of everything.
- **What's New always shows the last ten versions** - It used to show only what came since the
  version you were on, which with a release every few days was usually one note.

## 0.1.81

- **Every assembly step shows the joints it cuts** - The build sheets now give each mortise and
  its tenon where they are made, measured from both parts' reference faces, with a link to each
  part's sheet.
- **What's New can be read at a glance** - Every note opens with a line saying what it is, so you
  can skim the list and read the detail only where you want it.

## 0.1.80

- **Change one number and the whole piece resizes** - Name the numbers a design is built from, a
  width or a stock thickness, and every part that uses one follows it (#9).
- **A component remembers how it was built** - Change a number and it is built again rather than
  stretched. Resizing one copy leaves the others alone (#9).
- **Select a component to change its numbers** - They are in the tray's Sizes panel, a box each
  (#9).
- **Anything you have drawn can be given numbers too** - Group it, and Entity Info offers to read
  it back so its sizes can be named (#9).

## 0.1.79

- **Set the mortise depth your machine can cut** - The Joinery panel takes both depths for
  biscuits and loose tenons. Left empty, they are what WoodSketch works out (#16).

## 0.1.78

- **Choose your loose tenon and where it goes** - The tenon, how deep it goes into each part,
  where each mortise sits, and your joiner's own depth stops, so it picks a setting you have.
  Depths are in whole millimeters now (#16).

## 0.1.77

- **A door's panel goes in whichever edge you groove first** - Letting it into the stiles no
  longer stops the rails from taking it (#17).
- **Doors are a template of their own** - Give it a size and get a frame-and-panel or slab door
  to hang on anything, not only a WoodSketch cabinet (#17).

## 0.1.76

- **The Mac builds are signed and notarized by Apple** - App and installer both, so they open on
  any Mac instead of macOS offering only to move them to the Bin.

## 0.1.75

- **A graphics card that won't draw no longer stops WoodSketch** - It starts on another way of
  drawing by itself and says in the status bar which and why (#13).
- **A graphics error keeps your drawing open** - The app stays up and saveable, and the card's
  own words go into Help > Report a Problem (#13).
- **Problem reports name the graphics driver** - Or say it wouldn't give one, instead of showing
  two question marks.

## 0.1.74

- **Every tray panel has a header bar with a ✕** - Window > Default Tray brings one back, or shows
  and hides them all, and what you leave open is remembered.
- **Updates and reports work on a VPN or a managed network** - They trust the certificates your
  computer trusts, so re-signed traffic no longer stops them (#14).

## 0.1.73

- **Esc no longer throws away a shape you started on a group** - The corner you placed stays where
  it is and the shape finishes outside the group. Thanks to @clems71 (#11).

## 0.1.72

- **Flip Along mirrors what's selected where it stands** - In the Edit menu and the right-click
  menu, along red, green or blue, or a single group's own axes. One copy of a shared component
  becomes the other hand.

## 0.1.71

- **WoodSketch speaks Portuguese** - View > Language is in the menu bar, and a computer set to
  Portuguese starts in it. Thanks to @jmartsdesign for writing it (#10).
- **The Small house's baths can be walked into** - Fixtures down one wall, a 34" lane past them,
  and the door at the end of its wall rather than the middle.

## 0.1.70

- The tools' names are translated now -- Push/Pull, Offset and the rest come from the language
  file, so a translation covers them along with everything else (#10).
- A comma works as a decimal point: `38,5` is thirty-eight and a half. For several lengths at
  once, separate them with a semicolon and the commas stay decimal: `5,5';6'`. A comma on its
  own still separates, so `3,5` is two lengths. Thanks to @jmartsdesign for working it out.
- Seven words that were still built into the program now come from the language file too: the
  Start page's New heading, a Change button in the Joinery panel and its tooltip, and four more.
- Dovetails start with more, narrower tails -- about 1 1/8" each, so a 6" drawer side gets four
  rather than two. Two tails 2" wide was the old suggestion and it looked like a jig set wrong.
- Hovering Tails, Pins or Half pins now says what a tail, a pin and a half pin are, rather than
  assuming you already know.
- Small house: both baths are framed 60" clear, the width an alcove tub drops into, and laid out
  around their doors. A tub used to run through the wall into the next bathroom and stand right
  behind the door, and a toilet poked out through the other doorway into the bedroom.
- Small house: the doors start hidden, since they stand between you and every room. One click in
  the Tags panel brings them back -- and with them, their five doors in the cut list.

## 0.1.69

- Fixed: the Start page hid windows that opened behind it. About, What's New, the feedback forms
  and the Cut List now show over it.
- The Start page's menu bar keeps only File and Help. The rest act on the drawing behind the
  page, and come back on leaving it.
- Fixed: cancelling the Open or Import dialog from the Start page dropped you onto an empty
  drawing. It stays on the page now.

## 0.1.68

- Fixed: an update that downloaded while the Start page was open never offered to install.
  "Restart to update" now shows across the top of the page.

## 0.1.67

- The translation now covers the whole program -- every panel, window, dialog and status line.
  763 phrases, up from 132.
- Fixed two English slips: "1 loose entities" and "1 parts need a material".
- Still English on purpose: the command line and MCP server, and the names of tools, materials
  and templates.

## 0.1.66

- WoodSketch can be translated. Every word it says comes from a language file, so a translation
  is one text file and needs no programming (`docs/TRANSLATING.md` says how).
- Every language ships in the one program, and **View > Language** switches between them without
  a restart. It opens in your computer's language if it knows it.
- A part-finished translation shows English in its gaps. Thanks to @jmartsdesign for asking (#10).

## 0.1.65

- Walk goes where you point it. Walls, shut doors and worktops no longer stop you: a drawing is
  a thing being designed, not a place with rules, and being shut out of a room by a door you
  haven't hung yet helps nobody. What does hold you up is the floor, and the floor is whatever
  is under your feet — the ground, a porch deck, or the joists when you are up in the attic. The
  eye rides 5' 8" above it, and a height you type changes that.
- F flies, which lets go of the floor; E and Q (or PageUp and PageDown) go up and down, and
  using them takes off. F again lands you on whatever you are over.
- The Small house is framed properly now: cripples over every header and under every rough
  sill, blocking between the studs on the drywall's seam, and a fascia and soffit closing the
  rafter tails at the eaves. About two hundred more pieces, and a takeoff you could believe.
- Its doors have knobs, with roses, in satin nickel. They are hardware rather than wood, so
  they are counted in the shopping list and kept out of the cutting diagrams.
- Fixed: with View > Wood Movement on, opening one drawing after another left the first one's
  arrows floating in the air over the second, pointing at wood that wasn't there.

## 0.1.64

- A sixth sample, and a much bigger one: a Small house. A stud-framed 2 bed, 2 bath with a
  kitchen, a living room and a covered porch — about seven hundred and fifty pieces, from the
  studs and rafters to the sheathing cut round the windows and the board on the walls. It is
  there to show the app handles a building and not only the furniture in it: most of what it is
  made of isn't wood at all, and concrete, drywall, glass and shingles are listed as what they
  are and left out of the cutting diagrams.
- Its parts are tagged in folders — Shell, Roof, Inside, Outside — so the Tags panel takes it
  apart a layer at a time: hide the roofing and you are looking at rafters, hide those and the
  ceiling and you are standing in the rooms.
- Samples are built on a thread now, with a bar saying how far along it is. The house takes a
  couple of seconds, and the window used to stop answering for as long as a sample took.

## 0.1.63

- Two more samples on the Start page. A Dining table: aprons tenoned into cherry legs, a
  rounded-over top, and the top let to move with the seasons so the movement check passes
  rather than warning. A Kitchen run: five base cabinets, seventy-five parts, showing the cut
  list, the sheets to buy and the hardware counted on something the size of a real job.
- Samples are checked for wood movement warnings as well as parts and joints, so one can't
  start opening with a warning on its movement tab without somebody deciding that's right.

## 0.1.62

- A Start page: File > Start Page, and on the way in. New drawing in inches or millimeters,
  Open, Import, the drawings you had open lately, and samples. It sits over an empty drawing
  rather than in front of the app, so Esc goes straight to the drawing with nothing to clear.
- Three samples to take apart: a Bookshelf (dadoed shelves, the cut list and cutting diagrams),
  a Nightstand (dovetailed drawers on slides, with the hardware counted) and a Workbench (a
  mortise-and-tenon base under a glued-up maple top, with the movement check). They're built
  when you open one, from today's joinery, so they show the app as it is rather than as it was.
  Opening one leaves it unsaved, so Ctrl+S asks where to put it.
- The Start page's cards show a picture of what they open: each sample and each recent drawing
  is drawn on a thread of its own while you read the page, so nothing waits on it. Pictures are
  kept between runs, so after the first time the page opens with them already on it.
- Units belong to the drawing now, not to the app: View > Units is saved with it, and opening a
  drawing shows the sizes it was drawn in instead of whatever was last chosen. Drawings made
  before this keep showing in inches, which is what they were drawn in.

## 0.1.61

- While drawing a board, tap W to mirror it without changing the way it runs: lumber turns over
  its width, then its thickness; sheets and solid wood turn over their thickness.

## 0.1.60

- An assistant can group parts that are already drawn (`add_group` over MCP), instead of
  rewriting the whole project to put a drawer together. Asking for a group no longer rebuilds
  everything.
- Building from a recipe says that the drawing is no longer saved to its file. It never did, so
  the app quietly stopped showing changes after a rebuild and the only clue was that nothing
  happened until you asked why.

## 0.1.59

- What's New reaches back to 0.1.54 rather than ten versions, so the list is the run of recent
  work instead of trailing off into older releases. Ten remains the most it shows.

## 0.1.58

- An AI assistant working through `woodsketch-cli` no longer writes over changes you made in
  WoodSketch. If you edit the drawing and save while the assistant has it open, its next edit is
  refused with a note saying so, rather than replacing your work; it can take your changes and
  carry on, or overwrite them deliberately. 0.1.56 stopped the app losing the assistant's work;
  this is the same protection the other way round.
- A SketchUp model or a recipe opened over MCP is never written back to. Editing after opening a
  `.skp` would have written drawing JSON over the SketchUp file.
- Building a new drawing lets go of the previous one's file, so the next edit can't quietly
  overwrite an unrelated project.

## 0.1.57

- Help > What's New gathers the last few updates in one window, each under its version, instead
  of one release at a time. After an update it shows everything since the version you were
  running, so skipping four updates no longer means reading four pages (or missing three of
  them). The notes are built into the app, so it works with no connection.
- Each release's notes on GitHub now carry the nine versions before them in a folded block, for
  the same reason: releases are small and frequent, and one on its own reads like nothing much
  happened.

## 0.1.56

- The drawing follows its file. When something else changes the open drawing (an AI assistant
  designing through `woodsketch-cli`, a synced folder, a checkout), WoodSketch notices and reads
  it again, so you watch the piece take shape instead of closing and reopening it (#6). The view
  stays where you left it, and the reload is a single undo step, so Ctrl+Z goes back to the
  drawing as it was. If you have unsaved changes of your own, it asks which to keep rather than
  choosing for you.
- Over MCP, `save` (or `open`) names the drawing's file, and every edit after that is written
  there as it's made, which is what the app follows.
- Drawings are now always written whole: a temporary file, renamed over the top. A program reading
  one as it's saved can no longer catch it half-written.

## 0.1.55

- Help > Problems and Ideas opens everything people have reported or suggested, so you can see
  whether something is already known (and what's been fixed) before writing it up.

## 0.1.54

- Tapping Ctrl during a Move makes a copy again (#5). egui reports the Control key as a key press
  of its own as well as a change of modifiers, and that press was being taken for the start of a
  chord, which cancelled the tap.

## 0.1.53

- Help > Discussions opens the project's GitHub Discussions, for asking how to do something,
  saying what WoodSketch should handle next, or showing a piece you've made.

## 0.1.52

- `THIRD-PARTY-NOTICES.md` is installed beside the app: every package WoodSketch is built with,
  its license and its copyright notices, so the attributions those licenses ask for travel with
  the program rather than living only in the repository.

## 0.1.51

- The Windows installer, the app and `woodsketch-cli` are signed with Azure Artifact Signing, so
  Windows names the publisher instead of calling it unknown. SmartScreen may still warn on the
  first downloads, until the signature earns a reputation. macOS and Linux are unsigned for now.

## 0.1.50

- File > Export > DXF for CNC and SVG for CNC: every part in the cut list laid out flat, seen from
  its face, at full size in inches or millimeters, each labeled with its letter, count and stock.
  The outline to cut out and through holes; dados, grooves, rabbets, mortises and tenon cheeks as
  pockets, on DXF layers named by depth (`POCKET_0_250IN`) or grey in the SVG; what to cut from the
  back after turning the part over on its own layers. Cuts a router can't make from a face (a
  mortise in a leg's side, a pocket screw's angled bore, dovetail pins) are listed above the part,
  not drawn.
- For AI assistants: `export` writes `.dxf` and `.svg` too.

## 0.1.49

- Two-color toolbar icons, as SketchUp has: a dark outline over an amber fill, in the logo's wood
  colors (maple over amber in the dark theme).

## 0.1.48

- Crash reports also list the calls in WoodSketch that led to the crash, so it can be found and
  fixed without asking you how it happened.

## 0.1.47

- If WoodSketch crashes, the next start says so and offers to report it: Report a Problem opens
  filled in with what went wrong and where in WoodSketch's code (paths and your name taken out),
  for you to read before sending.
- Problem reports name the OS version (Windows 11 Pro 10.0.26100, not just "windows").

## 0.1.46

- Pocket screws drill real pocket holes: a 3/8" bore at 15° from the hidden face, stepping down
  to a pilot that comes out of the middle of the end, shown in the drawing and on the build sheet
  (they were listed but not drawn). Remove takes them out again.

## 0.1.45

- Angled joints on copies of a shared component: cut every copy alike (Joinery panel's Cut every
  copy, `every_copy` in recipes), or only the one picked, which becomes a component of its own.
- Remove (and Change) now work on a joint whose part was changed by hand elsewhere since (a board
  lengthened after its dado was cut); a change right where the joint is still asks for Undo. An
  angled joint whose parts were changed by hand since is no longer taken out (that lost the change).
- Push/Pull: pushing a pocket's or dado's floor back up flush closes it, as in SketchUp (it was
  refused).
- For AI assistants: angled housings read back from a drawing as housings.

## 0.1.44

- Fit allowances for biscuit and loose tenon slots, haunched tenons and angled tenons (Joinery
  panel's Fit, `fit` in recipes).
- Dovetails: set the pin and half-pin widths, for narrow hand-cut pins or a machine-cut look.
- Entity Info lists each joint cut once, and says which end it's at when two read alike (a
  drawer front made as copies).
- Build sheets: a brace or other part at an angle slides out along its own length in the step
  pictures.

## 0.1.43

- For AI assistants: recipes take tags (folders, hidden ones) on parts, copies, groups and
  templates, hardware parts, drawer and door groups, and profiles on only some edges; drawings
  read back with all of them, hidden things included (they come back hidden).
- For AI assistants: renders pick out parts inside groups and templates by name, and builds
  report their progress step by step.

## 0.1.42

- For AI assistants: recipes can draw shaped parts as an outline cut through the board's
  thickness (angled ends, tapers, curved aprons, brackets), with curves and cut-outs.
- For AI assistants: parts can be turned at compound angles (a leg splayed two ways), and such
  parts read back from a drawing keep their own length, width and thickness in the cut list.

## 0.1.41

- For AI assistants: parts that aren't plain boxes (angled ends, tapers, curves, cuts made by
  hand, parts turned at compound angles) now keep their exact shape when a drawing is read back as
  a recipe, so an assistant changing one part of a SketchUp model leaves the rest as drawn.

## 0.1.40

For AI assistants and scripts (`woodsketch-cli`, its MCP server):

- Change a design a piece at a time: add, change or remove a part, a joint or a profile, and the
  drawing is rebuilt (an edit that wouldn't build changes nothing and says why).
- Any drawing, including ones made by hand or opened from SketchUp, reads back as a recipe
  (`woodsketch-cli recipe`), so an assistant can change it the same way.
- Recipes can now place copies of a part (legs turned to each corner), turn parts (braces), set
  grain, cut and reference faces, add edge profiles, and make angled joints.
- A JSON Schema for recipes (`woodsketch-cli schema`), renders in the dark theme, from any angle,
  with parts highlighted, and the command line on its own as a download on each release.
- Joints now keep the sizes they were made with, however they were made, so Change in the Joinery
  panel starts from them.

## 0.1.39

- Center Arc and Pie: turning all the way round now closes a full circle (it snaps shut within a few
  degrees) instead of starting over, so it makes a face ready to push into a hole. Backing off opens
  it again; typing 360 works too.

## 0.1.38

- Assembly step pictures pull each part out the way it goes in: a shelf slides off its dados, a
  back pulls away behind.
- Butt joints say where the screws go ("Screw through the bottom into the side's end"), or to
  clamp or pocket-screw when that fits.
- Leaders bend around parts that would be in their way.
- A part with more than four places cut gets a table of where the cuts are, instead of crowding
  its views with dimensions.

## 0.1.37

- Assembly pages: a picture for each step, with what's together already in gray and the parts
  going on in color, labeled.
- Parts with no joints made get a glue-up order too, taken as butt joints (glued and screwed), and
  the page says so.
- Parts at an angle (braces, splayed legs) count as touching only where their faces actually meet.

## 0.1.36

- Build sheets: each cut's place along the part, its length and its depth are dimensioned on the
  views; edge profiles are drawn in orange and named; cuts at the same spot share a row.
- Reference end: Entity Info > Pick, then click an end, and lengths are measured from it.
- The traditional face mark (a loop running to the reference edge) and edge mark (a caret pointing
  to the reference face) on the build sheet and on the model.
- Assembly pages: labels the right size again, leaders that keep clear of other parts, slides
  mounted "on both" box sides, and which copies of a part take which joint ("Side apron on 2").
- Parts alike but drawn a little differently (an extra seam) share one build sheet.

## 0.1.35

- SketchUp files: dimensions and text come in on the geometry they're attached to, construction
  lines come in as short dashed guides, and softened or hidden edges stay out of sight (curves look
  smooth again).
- SketchUp files: wood parts sized like lumber (2x4s, 2x10s, 5/4 decking) come in as lumber, so
  they're bought as lumber in the cut list. When a material has both (a 2x4 frame and 3/4" slats),
  the lumber parts get a lumber copy of it.

## 0.1.34

- SketchUp files open with everything in them: groups were being left out, so walls, rooms and
  anything you had grouped in SketchUp was missing. Groups now come in as groups, named as in
  SketchUp.
- Things hidden in SketchUp (Edit > Hide) stay hidden: they go on a "Hidden in SketchUp" tag,
  which you can show from the Tags panel.
- SketchUp guide lines come in too.

## 0.1.33

- Directions are sticky too: once a line follows red, green, blue or an edge, it holds a little
  farther out unless another direction is clearly closer.
- Circle and Polygon: near the circle through a point you passed over, the rim snaps through it
  ("Through point").

## 0.1.32

- Rotated Rectangle (Draw menu): a rectangle at any angle. Click two corners for the first side,
  then move across.
- Rectangle: the far corner lines up with points you passed over (dotted line, as Line does).
- Arc: the end point infers like a line: along red, green or blue, parallel or perpendicular to
  an edge, lined up with a point.
- Snapping is "sticky": a point you snapped to holds until another is clearly closer, so it no
  longer flickers between two points near each other.

## 0.1.31

- A face you close by drawing lines now faces the same way as the faces around it (a box closed
  by hand faces out all round).
- Guide lines snap where they pass through a face.
- Offset snaps its distance to points you pass over.
- Tape Measure: measure (tap Ctrl to Measure), then type the length it should be to resize the
  whole model (one undo step).
- Scale: hold Shift to switch between even scaling and stretching.
- Move: rotation grips are hidden on faces too small on screen to use.
- New Center Arc, 3-Point Arc and Pie tools (Draw menu and the tool set). Pie closes into a face.
- Rotate and Protractor: off a face, the protractor stands in the plane you see most squarely
  (through the edge under the cursor), never edge-on.

## 0.1.30

- Double-click a text note to change its words in Entity Info; a selected dimension shows its length
  there.
- Dimension: click along an edge to dimension the whole edge in one click.
- View > Dimensions and View > Text show or hide them on their own.
- Type `[x,y,z]` before the first click to start Move, Tape Measure, Circle or Arc at that point.
- Walk: E and Q (or Page Up and Page Down) go up and down, the mouse wheel sets the speed, walls
  stop you, and typing a length sets the eye height.

## 0.1.29

- Dimensions tool (Tools > Dimension): click two points, then move out and click (or type how far
  out) to place a dimension. It always shows the current length, so it stays right as the
  drawing changes.
- Text tool (Tools > Text): click a point, then where the words go. It starts with the part's name
  or the edge's length; type your own words and press Enter.
- Dimensions and notes are saved, selected, moved, copied and erased like guides, and stay when
  guides are hidden or deleted.

## 0.1.28

- Walk (Camera > Walk): look around with the mouse and walk with W A S D or the arrow keys, Shift
  for faster, Esc to stop.
- Line: type a length, then another right after (before moving the mouse) to change that line.
- Rectangle: snaps to a square or a golden rectangle when it's close, and says so.
- Circle and Polygon: arrow keys stand them along an axis (Right red, Left green, Up blue).
- Polygon: tap Ctrl to measure the radius to a side's middle instead of a corner.
- A guide made while guides are hidden shows them again.

## 0.1.27

- Polygon tool (Draw > Polygon): a hexagon to start; type `8s` for an octagon.
- Protractor tool (Tools > Protractor): pick a center and a starting direction, then an angle
  (15° snaps, or type one) for an angled guide line.
- Push/Pull: tap Ctrl to keep the face, making a new one and walls from it (a board's end
  pulled out keeps a seam where it was).
- Offset: double-click a face to offset it by the last distance again.
- Line and Rectangle: type `[x,y,z]` before the first click to start at that point.

## 0.1.26

- Works with your AI assistant: `woodsketch-cli`, installed with the app, builds a drawing from
  a project recipe (JSON) and writes the cut list, cut sheet, build sheets, wood movement check,
  OBJ/STL and pictures. `woodsketch-cli mcp` lets Claude and other assistants design with
  WoodSketch directly. See docs/AGENTS.md.

## 0.1.25

- Dark mode: View > Theme > Dark (or Follow System to match your computer). The panels go
  charcoal, the drawing gets a dusk sky and a dark ground, and the labels on the model follow.
  It's remembered next time. Printed sheets stay light.
- The sample drawing has a door with a floating solid panel and a bench top with glued
  breadboard ends, to try View > Wood Movement on.

## 0.1.24

- Wood movement: a solid panel let into grooves floats there and isn't flagged; tick "Fastened so
  it can move" in Entity Info for a part on tabletop buttons, figure-8s or slotted screws. Both are
  listed under "Allowed for" in the Wood movement tab.
- View > Wood Movement: an arrow across each solid-wood part with how much it moves, red where a
  part it meets holds it, green where it's free.
- Materials: "Moves like" picks the species a custom wood moves like; the Wood movement tab names
  woods it has no data for.

## 0.1.23

- Report a Problem and Send Feedback no longer need a GitHub account: Send posts it, and you get
  the link to the issue it made. You can leave your email for questions; only the developer sees
  it, it's never posted. Open on GitHub instead is still there.
- In that form the title has focus, and Tab and Shift+Tab move between the title and description.

## 0.1.22

- Fix: a selected part with joinery (dovetails, a notched outline) no longer shows a flickering
  striped pattern over its faces.

## 0.1.21

- Help > Report a Problem... and Help > Send Feedback...: write what happened (or your idea), see
  exactly what goes with it (version, system, graphics card, units, the last error with file paths
  taken out, and counts from the drawing; no names, no files), then open it as a GitHub issue to
  submit. When a reported problem is fixed, the issue closes with the version that has the fix.

## 0.1.20

- Reference face and edge: Entity Info > Reference > Pick, then click the part's wide face or long
  edge. They're marked in blue on the selected part (shared by copies of a component).
- Build sheets place each cut from them: the reference face and edge marked on the views, each
  cut numbered with its distance from the reference edge, and a "Where the cuts are" list (from
  the left end, from the reference edge, how deep from the reference face).

## 0.1.19

- Build sheets: a part made as copies (four legs from one component) lists each of its cuts once,
  with how many ("In 2 places", "At both ends"), instead of once per copy; the assembly pages
  count a joint only where its cuts are.
- Parts alike, or mirror images of each other (a left and a right side), share one page: "Make 2,
  a mirrored pair".
- A glued-up part's views show its boards (named as in the cutting diagrams), their seams, and
  the growth rings alternating across the end.

## 0.1.18

- Fix: two parts that are copies of components joined somewhere else (a drawer whose sides and
  front and back are copies, dovetailed at one corner) no longer show as "Already joined" at a
  corner that only butts; the Joinery panel offers the joint there and says the copies are
  joined elsewhere.

## 0.1.17

- Build sheets: the exploded drawings label each part beside the drawing with a leader line to it
  (drawers and doors by name); hardware is said at the step it's used (hinges and pulls as a door
  is hung, slides on the drawer box's sides, a pull once its front is on); the part views dash the
  edges hidden behind the part (a dado on the far face, a mortise's bottom).

## 0.1.16

- Updating reopens the drawing you had open (after "Save changes?").
- Wood movement: a board held the same way by several parts gets one warning naming them all
  ("where it meets Panel and 2 × Side"), not one per part.

## 0.1.15

- Assembly instructions: the build sheets end with a page for each assembly (a table, a drawer, a
  cabinet), sub-assemblies first, with an exploded drawing labeled with the cut-list letters and the
  glue-up order: frames first (two aprons between their legs), then what joins them; panels in
  grooves slid in without glue; tops and backs fastened after (a solid-wood top with fasteners
  that let it move); drawers fitted and doors hung last; the hardware to install.
- File > Print Build Sheets..., the same sheets as the Cut List window's button.

## 0.1.14

- Fix: Help > Release Notes and the "What's new" links now open in your browser.
- Linux: the app is built with its X11 and Wayland window support.

## 0.1.13

- **Millimeters**: View > Units shows every length in millimeters (to 0.1) and reads a number typed
  without a unit as millimeters; inches stay the default.
- Merging faces (erasing a seam, angled joints) no longer leaves stray corners on straight edges,
  and faces painted on their own keep their paint through an angled joint.
- **Right-click menu** in the drawing: right-clicking selects what's under the pointer (unless
  it's already selected) and offers Cut, Copy, Paste, Delete, Make Group, Make Component, Explode,
  Make Unique (for a copy of a shared component) and Reverse Faces.
- **View > Guides** shows or hides every guide; hidden guides aren't drawn or snapped to.

## 0.1.12

- **Templates, more choices**: the wood (change it later with Change size), the stock thickness
  (cabinet case, drawer box, face frame), adjustable cabinet shelves on shelf pins (counted in
  the shopping list), which side a single door hinges on, middle rails in a face frame, and a
  table's leg size, apron width and top thickness. Drawer fronts over 24" wide get two pulls.
- **Change starts from the joint's own sizes**: every joint keeps the numbers it was made with,
  and Change fills the Joinery panel in with them (angled joints too, which now have Change).
- **Fit allowance** for mortise and tenon and for dowels: a "Fit" size cuts the mortise (or the
  holes) that much bigger than the tenon (or dowels), and the mortise that much deeper.

## 0.1.11

- Release notes: Help > Release Notes, a "What's new" link in Help > About, and a note in the
  status bar after an update.

## 0.1.10

- **Angled joints.** Parts meeting at an angle (a knee brace into a post, a rafter into a ridge)
  can be joined: an angled mortise and tenon (shoulders trimmed to the post's face, a tenon
  through the middle into a mortise of its exact shape) or a housing. Draw one part's end into
  the other; the overlap sets the depth. The Joinery panel offers them when parts aren't square.
- Remove puts angled joints back as drawn. Joining one copy of a shared component makes that copy
  its own, so a mirrored copy isn't cut on the wrong side.

## 0.1.9

- Tags drag by the whole row (not just the name), with an open hand over a row and a closed hand
  while dragging.

## 0.1.8

- **Drawers and doors fitted to a cabinet's openings.** Each opening of a Cabinet template can be a
  drawer (a dovetailed box on side-mount slides, a front and a pull) or doors (a pair over 24",
  slab or frame-and-panel, with concealed hinges). Fronts overlay or inset; Change size refits them.
- **Hardware as parts:** slides, hinges, pulls and knobs, counted in the shopping list and left out
  of the cut list and build sheets.
- Drawers and doors no longer raise wood-movement warnings against their case.

## 0.1.7

- Drag tags into folders (onto Untagged for the top level).
- Cedar boards (solid wood) in the library.

## 0.1.6

- **Tag folders**, like SketchUp's: a tree in the Tags panel, folders that hide everything inside,
  "Move to" on right-click, and `Folder / Tag` names in Entity Info.
- SketchUp import reads which tags are hidden and their folder tree.
- Cedar Lumber in the library; standard lumber now includes 5/4 decking and 6x posts.

## 0.1.5

- **Big models draw fast:** each component is drawn once and placed by the graphics card. A
  729,000-face deck's first frame went from 1.2 s to 0.06 s, and a redraw after an edit from 1.2 s
  to 0.03 s.
- SketchUp materials that aren't wood (metal, glass, colors) come in as Other: listed with the
  parts, left out of cutting diagrams and build sheets.

## 0.1.4

- SketchUp import about 150 times faster on big models, and faces it used to skip now come in.
- Updates: the status bar shows the download, and "Restart to update" is green.

## 0.1.3

- **Open and import SketchUp files** (SketchUp 2021 and later): components, faces, materials and
  layers, read straight from the file (no SketchUp needed). File > Open opens one as a new
  drawing; File > Import SketchUp Model adds one to yours.
- Flat things (2D people, outlines) aren't cut-list parts.

## 0.1.2

- **Templates:** a cabinet, drawer, face frame or table from a few sizes, with its joinery cut;
  Change size rebuilds it.
- **Copy and paste:** Ctrl+C / X / V (the paste follows the mouse until you click), Paste in Place,
  Duplicate (Ctrl+D); pasting into another drawing brings materials, joints and profiles along.

## 0.1.1

- The WoodSketch icon on the app, the window and the installers.

## 0.1.0

- The first downloadable beta: installers for Windows, macOS (Apple silicon and Intel) and Linux,
  with updates from inside the app.
