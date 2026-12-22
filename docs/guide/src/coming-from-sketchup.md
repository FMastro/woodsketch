# Coming from SketchUp

WoodSketch is built to be familiar on purpose. If SketchUp is in your fingers, most of it will
transfer without you thinking about it. This page is the short list of what's the same, what's
different and what isn't there.

It is worth reading once. The differences are few, but two of them will trip you up on the
first afternoon if nobody tells you.

## The same

- **The tools and their keys.** `L` line, `R` rectangle, `C` circle, `A` arc, `P` push/pull,
  `M` move, `Q` rotate, `S` scale, `F` offset, `T` tape measure, `E` eraser, `B` paint bucket,
  `O` orbit, `H` pan, `Z` zoom, Space to select. The full table is in
  [Tools and keys](reference/tools.md).
- **Axes and units.** Z up, red = X, green = Y, blue = Z.
- **Just type.** No clicking into a field: start typing and it goes to the Measurements box.
  `Enter` commits, `Esc` clears. Type after you finish a shape to correct it.
- **Inference.** Endpoints, midpoints, on-edge, intersections, axis locks with the arrow keys,
  "from point" alignment.
- **Groups and components.** `G` groups, `Ctrl+G` makes a component. Double-click to edit
  inside, `Esc` or a click outside to come back out. The Outliner shows the whole tree.
- **Entity Info** and the tray of panels down the right-hand side.
- **Push/Pull**, including double-click to repeat the last distance.
- **Orbit, pan, zoom** on the same mouse buttons and the wheel. `Shift+Z` zooms to extents.
- **The rest of the Camera menu**: `Zoom Window`, `Previous` and `Next` views, `Field of View`
  (an angle or a lens, `35mm`), `Position Camera` and `Look Around`. Position Camera stands the
  eye on what you click at eye height and hands over to Look Around, as SketchUp's does.
- **The Axes tool**, with SketchUp's three clicks (origin, red, then the side green is on) and
  its double-click to move them without turning them. `Tools > Reset Axes` puts them back.
- **Tools > 3D Text**, with the same Place button: type the words, a height and a thickness,
  and the letters arrive as geometry carried on the cursor, to click down where you want them.
  They are real faces, so you can push them into a lid to carve a name or leave them standing
  proud of a sign.
- **Edit > Hide**, which turns into `Unhide` once what you picked is hidden, and `Unhide All`.
  `View > Hidden Objects` draws what is hidden as a ghost you can click, and the Outliner lists
  a hidden object greyed with `Unhide` on its right-click menu — so you can get something back
  without turning anything on first. As in SketchUp, `Unhide All` reaches only the group you
  have open: something hidden inside a group stays hidden until you open that group.
  There is no `Unhide Last`; `Ctrl+Z` is the same thing one step deep.
- **Edit > Lock**, turning into `Unlock`. A locked part can still be seen and still be snapped
  to — which is what it is for, as SketchUp puts it: a boundary to measure from without
  dragging it out of place. It can't be moved, opened, deleted or edited until you unlock it.
  A move that would take a locked part is refused whole rather than leaving it behind, its row
  in the Outliner says `(locked)`, and selecting it highlights it in red instead of blue.

**Invert Selection** (`Edit > Invert Selection`, `Ctrl+Shift+I`) and the right-click
**Select** submenu — Bounding Edges, Connected Faces, All Connected, All with same Material —
work as they do in SketchUp: each of them adds to what you already have rather than replacing
it. **Select all the walnut** is also one right-click on its row in the Materials panel, the way
a tag's things come back from a row of the Tags panel.

## Different

**Tags go on groups and components only.** In SketchUp you *can* put a layer on raw geometry,
and every SketchUp guide published in the last decade tells you not to. WoodSketch simply
doesn't let you, so the advice is the behaviour. Hiding a tag drops its instances out of the
drawing entirely — not drawn, not picked, not snapped to, not in the cut list. Hiding one
object with `Edit > Hide` is the other thing, and stays separate: a tag puts a whole class of
thing away, `Hide` is for the one part standing in your way right now, and `View > Hidden
Objects` shows only the second kind.

**Your tag folders stay the way you left them.** SketchUp opens every tag folder collapsed each
time you open a file, however you left it. WoodSketch saves which folders were folded with the
drawing, so the tree is the shape you left it in. Folding a folder isn't an edit — it starts no
undo step and puts no `*` in the title — any more than orbiting the view is.

**Shift gathers tags and materials.** `Select All Tagged` replaces the selection, as you would
expect. Hold Shift and it adds instead, so you can collect several tags into one selection a tag
at a time: right-click Rafters and select, then Shift and right-click Joists and select, and you
have both. The Materials panel's `Select All with This Material` works the same way.

**A comma is a decimal point.** Half the world writes `38,5`, so `38,5` is thirty-eight and a
half. Which means a comma can't quietly be a separator: to type a list of lengths, use a
semicolon — `5,5';6'` is five and a half feet by six feet. Type a semicolon anywhere in the
entry and every comma in it is a decimal point.

**Units belong to the drawing.** Not to the program and not to a template. A drawing made in
millimetres opens in millimetres on anyone's machine. `View > Units` changes it.

**Feet and inches is one of the three.** `View > Units` offers inches, feet and inches, or
millimetres, and feet and inches is SketchUp's Architectural format: `123"` is written `10' 3"`.
Two differences from SketchUp there. A length under a foot stays plain inches, so a board's
thickness reads `3/4"` and never `0' 3/4"`. And where the Measurements box is showing a single
length it says the inches as well, like `10' 3" (123")`, because a piece is read in feet and a
fence is set in inches; SketchUp makes you pick one of the two and live without the other. A
number typed without a unit is still inches whichever is chosen, exactly as it is there, since
feet are how an inch is written rather than something else to measure in.

**Moving a part into a group is Cut and Paste in Place, as it is in SketchUp.** The Outliner
shows the tree but does not yet re-parent by dragging in it, so to put a part you have already
drawn inside an existing group: select it and cut it (`Ctrl+X`), open the group you want it in
(double-click it, or open it from the Outliner so the breadcrumb shows you are inside), then
`Ctrl+Shift+V`. The clipboard holds world coordinates, so the part lands in the same spot it was
cut from, now inside the group. Close the group when you are done. Going the other way, if you
open the group *before* you draw, the new part is made inside it and there is nothing to move.

**Parts know they're wood.** This is the real difference and it's why the app exists. A group
can have a species, a grain direction, a sawing (flat-sawn or quartersawn), a reference face
and edge, stock it is cut from, joints to its neighbours and an edge profile. From that you get
a cut list, cutting diagrams, a shopping list, build sheets and a wood-movement check. There is
no equivalent in SketchUp without an extension.

**The Board tool (`W`) has no SketchUp counterpart.** You pick real stock — Red Oak, 3/4" — and
draw a board in it, rather than drawing a box and telling it what it is afterwards.

**Joints are made, not drawn.** Select two parts and the Joinery panel offers the joints that
suit how they sit, then cuts both parts. The joint is remembered, so it can be changed or
removed and the parts rebuilt without it. See [Joints](reference/joints.md).

**Scale behaves itself on a single group.** Scaling one group scales along its own axes into its
transform, so the cut list still measures the part correctly through it.

**Dynamic components are not imported.** WoodSketch has its own
[parametric components](reference/templates.md) — a group that remembers the recipe it was
built from, so changing a number rebuilds the piece rather than stretching it. SketchUp's
dynamic-component formulas speak to SketchUp's attribute model and are deliberately left alone.

## Not there

Some of this will come; some of it is out of scope for a woodworking tool. Either way, don't go
looking:

- **Follow Me**, **Solid Tools**, **Sandbox** and terrain.
- **Styles**, **Scenes** and animation, **section planes**. A drawing does keep the view you
  left it at, so opening one looks from where you were, but there are no named views to flip
  between.
- **LayOut**. Build sheets and the cut sheet are the shop-drawing answer here, and they are
  generated rather than drawn.
- **Extensions / the Ruby API.** There is instead a command line and an
  [MCP server](https://github.com/FMastro/woodsketch/blob/main/docs/AGENTS.md), so an AI
  assistant can build and edit drawings and the app follows along live.
- **Rendering.** The viewport is the view; there is no photorealistic output.
- **Match Photo.** A photo or a plan comes in as a
  [reference image](reference-image.md) placed by its two corners, as SketchUp's own is, so a
  plan whose width you know arrives at that width; a photo you scale afterwards. That is the
  woodworking half of it. Solving where the camera stood from the vanishing lines in a
  photograph is the other half, and is not here.
- **A font picker on 3D Text.** The letters are drawn in the one face the app carries, rather
  than in whatever is installed on the machine -- a drawing keeps the letters as geometry, so a
  font it was made with is not something the file could go looking for later anyway.

## Bringing your models over

**File > Open** reads a `.skp` saved by SketchUp 2021 or later, as a new unsaved drawing.
**File > Import SketchUp Model...** pastes one into the drawing you already have.

**Older than 2021?** Those files are a different format on disk rather than an older version of
the same one, so WoodSketch cannot read them directly. There is a way round it, found and written
up by K9reno in [discussion 37](https://github.com/FMastro/woodsketch/discussions/37): open the
old drawing in [SketchUp Free](https://app.sketchup.com) in a browser, save it there, then
download the copy it offers you. SketchUp Free writes the current format, so that copy opens
here. Compare what arrives against the original before you rely on it, because a round trip
through another program promises nothing. The overall size and the number of parts in the cut
list are the quick checks.

What comes across: component definitions and instances, top-level geometry, faces with holes,
materials (matched to WoodSketch's library by name), layers as tags and their folders, hidden
layers, hidden and softened edges, guides, construction lines, dimensions and text.

What doesn't: anything that was only ever a SketchUp concept — styles, scenes, dynamic-component
formulas. Materials whose names don't say what they are come in as "Other", which keeps them in
the parts list but out of the cutting diagrams; set the species yourself in the Materials panel
and they join in.

Lumber-sized parts are recognised as lumber on the way in, so a 2x4 wall arrives as 2x4s.

**From CAD rather than SketchUp?** DXF plans and shop drawings come in too: see
[Bringing in a CAD plan](cad-plans.md). DWG has to be saved as DXF first, which every CAD
program can do.
