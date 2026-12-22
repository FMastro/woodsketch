# Designing with WoodSketch (for AI assistants and scripts)

WoodSketch is a woodworking design app. You describe a piece of furniture as a **project recipe**
(JSON); WoodSketch builds a real drawing from it: boards cut from stock, real joinery cut into
them, a cut list with what to buy, cutting diagrams, build sheets for the shop and a wood movement
check. The person can then open the drawing in the WoodSketch app and keep working on it.

Setting this up rather than reading it? [Connecting an assistant to
WoodSketch](https://woodsketch.net/help/assistant.html) is the page for a person: where the
program is on each platform, and what to put in Claude Desktop's or Claude Code's configuration.

Two ways in:

- **MCP** (Claude and other agents): `woodsketch-cli mcp` serves tools over stdin/stdout. A build sends
  progress (each part, joint and group) to a client that asks for it. Call
  `guide` (this text), `build` with a recipe, check with `summary`, `select`, `movement` and `render`, then
  change it a piece at a time (`add_part`, `change_part`, `remove`, `add_joint`, `remove_joint`,
  `add_profile`, `add_group`, `change_stock`; `recipe` shows the whole recipe now), and `save` (a `.woodsketch` file; call it
  early, and every later edit is written there too, so the app shows your work as you go) and
  `cut_sheet` / `build_sheets` (HTML). `open` reads a drawing (`.woodsketch`, or a SketchUp `.skp`)
  back as a recipe, so a design made by hand can be changed the same way. A drawing whose
  read-back **loses** something (an imported model of a whole site, say) opens for reading and
  **refuses edits**, saying what was lost: every edit rebuilds the whole drawing from its recipe
  and saves the result over the original, so on such a drawing an edit would write back something
  that isn't what was opened. `open` finds that out by **doing** it: it builds the recipe it just
  read and measures the drawing that comes out against the one that went in -- overall size, how
  many parts the cut list holds, how many faces carry paint of their own, how many guides,
  dimensions and pieces of text stand in it -- so what it tells you is measured rather than
  guessed at, and a loss nobody thought of in advance is caught too.
  Open it with `"anyway": true` to accept that and edit regardless;
  `recipe` won't answer with a recipe too big to carry, so pass `"to": "<path>.json"` and it
  writes it to a file. The guide and the
  recipe's JSON Schema are resources (`woodsketch://guide`, `woodsketch://recipe-schema`), and the
  prompt `design` starts a project.
- **Command line**: `woodsketch-cli build recipe.json -o piece.woodsketch`, then `summary`,
  `select --material Walnut`, `cutlist`, `movement`, `render -o view.png --view iso`, `cutsheet -o cut.html`,
  `buildsheets -o build.html`, `export -o piece.obj` (or `.stl`; `.dxf` or `.svg` lay each part
  out flat for CNC: outline, through holes, pockets on layers by depth); `recipe piece.woodsketch`
  writes a drawing as a recipe, `schema` the recipe's JSON Schema. Run `woodsketch-cli help` for
  all of them.

## Coordinates and sizes

- Inches unless the recipe says `"units": "mm"`. A length is a number in those units, or text
  with its own: `"3/4\""`, `"19mm"`, `"1 1/2"`, `"2'6\""`.
- **Z is up.** X runs left to right, Y front to back (the front of a piece faces -Y).
- A **part is a box** (or an `outline` inside one, below). `at` is its lowest corner (smallest x, y and z). `size` is
  `[length, width, thickness]`; `length` names the axis the length (and the grain) runs along,
  `width` the axis the width runs along, and the thickness takes the third axis.
  - A shelf lying flat, 30" wide: `"size": [30, 11.25, 0.75], "length": "x", "width": "y"`.
  - A cabinet side standing up: `"size": [30, 11.25, 0.75], "length": "z", "width": "y"`.
  - A table leg: `"size": [29.25, 1.75, 1.75], "length": "z", "width": "x"`.
  - An apron along the front: `"size": [30, 4, 0.75], "length": "x", "width": "z"`.
- **Parts that are joined must touch** (a face against a face) or overlap. Place them exactly:
  a shelf between two sides starts where the left side ends.

## The recipe

```json
{
  "name": "Nightstand",
  "units": "in",
  "materials": [
    { "id": "cherry", "library": "Cherry" },
    { "id": "ply", "library": "Plywood" }
  ],
  "parts": [
    { "name": "Left side", "material": "cherry", "size": [24, 14, 0.75], "at": [0, 0, 0], "length": "z", "width": "y" },
    { "name": "Right side", "material": "cherry", "size": [24, 14, 0.75], "at": [17.25, 0, 0], "length": "z", "width": "y" },
    { "name": "Bottom", "material": "cherry", "size": [16.5, 14, 0.75], "at": [0.75, 0, 3], "length": "x", "width": "y" },
    { "name": "Shelf", "material": "cherry", "size": [16.5, 13.75, 0.75], "at": [0.75, 0, 12], "length": "x", "width": "y" },
    { "name": "Back", "material": "ply", "size": [21, 16.5, 0.25], "at": [0.75, 14, 3], "length": "z", "width": "x" },
    { "name": "Top", "material": "cherry", "size": [20, 16, 0.75], "at": [-1, -1, 24], "free_to_move": true }
  ],
  "joints": [
    { "kind": "let_in", "part": "Bottom", "into": "Left side", "options": { "depth": 0.25 } },
    { "kind": "let_in", "part": "Bottom", "into": "Right side" },
    { "kind": "let_in", "part": "Shelf", "into": "Left side" },
    { "kind": "let_in", "part": "Shelf", "into": "Right side" }
  ],
  "groups": [{ "name": "Nightstand", "parts": ["Left side", "Right side", "Bottom", "Shelf", "Back", "Top"] }]
}
```

### parameters

Named numbers the rest of the recipe is worked out from, so a piece resizes by one line instead
of twenty: `"parameters": [{ "name": "width", "value": 30 }, { "name": "stile", "value": 2.25 }]`.
A parameter may read the ones beside it (`{ "name": "opening", "value": "width - 2*stile" }`), in
any order; two that read each other are refused by name. `label` is what to call it on screen,
`choices` the values it may take.

Any length may then be arithmetic over them, written as text:

```json
{
  "parameters": [
    { "name": "width", "value": 30 },
    { "name": "height", "value": 24 },
    { "name": "stile", "value": 2.25 },
    { "name": "rail", "value": 2.25 }
  ],
  "materials": [{ "id": "oak", "library": "White Oak" }],
  "parts": [
    { "name": "Panel", "material": "oak", "size": ["height - 2*rail", "width - 2*stile", 0.25],
      "at": ["stile", 0.25, "rail"], "length": "z", "width": "x" }
  ]
}
```

`+ - * / ( )`, a comparison (`>`, `<`, `>=`, `<=`, `==`, `!=`) and `min`, `max`, `round`, `floor`,
`ceil`, `abs`, `if(test, yes, no)`. A bare number is in the recipe's units; a number can carry its
own (`300mm`, `24in`). Sizes people type -- `3/4"`, `1 1/2"`, `2'6` -- are read as lengths before
any of this, so a fraction never means division; inside a sum write `0.75` or `19mm`.

**Counts** follow them too -- a template's `shelves`, a joint's `count` -- so a case can hold a
shelf every foot and a cabinet two doors once it is wide enough:

    "sizes": { "height": "height", "shelves": "floor(height / 12) - 1" }
    "options": { "count": "if(wide > 24, 4, 2)" }

In a count a bare number *is* a count rather than a measurement, so a length inside one says its
unit: `floor(wide / 300mm)`, not `floor(wide / 300)`.

### materials

Each has an `id` the parts use. From the library: `{ "id": "oak", "library": "Red Oak" }`.
The library: Red Oak, White Oak, Hard Maple, Cherry, Walnut, Poplar, Pine, Cedar (solid wood);
Plywood, Pine Plywood, Baltic Birch Plywood, MDF, Hardboard (sheets); Pine Lumber, Douglas Fir
Lumber, Cedar Lumber, Pressure-Treated Lumber (dimensional lumber: 2x4s and such). Your own:
`{ "id": "teak", "name": "Teak", "kind": "solid wood", "color": [150, 100, 60] }` (`kind` is
`solid wood`, `lumber`, `sheet`, `hardware` or `other`).

A material starts out sold in US sizes, and the cut list can only cut a part from a size its
material is sold in: 12 mm plywood has no stock until somebody says it is sold. `stock` says what
the person can buy, on a library material or your own:

```json
{
  "units": "mm",
  "materials": [
    { "id": "ply", "library": "Pine Plywood", "stock": { "thicknesses": [6, 12, 18], "sheets": [[2440, 1220]] } }
  ],
  "kerf": 3,
  "parts": [{ "name": "Shelf", "material": "ply", "size": [600, 300, 12] }]
}
```

- Sheets: `thicknesses`, and `sheets` as `[length, width]` with the grain along the length.
- Lumber: `sections` as `[thickness, width]` measured, not nominal (a 2x4 is `[1.5, 3.5]`), and `lengths`.
- Solid wood: `thicknesses`, `lengths` and board `widths`.

Each list takes the place of that one and the lists left out stay as they are. `change_stock`
does the same to a drawing already open. The saw's kerf is the recipe's own `"kerf"`, beside
`materials` (1/8" if left out).

### parts

`name` (unique), `material`, `size`, `at`, `length`, `width`; optional:

- `tag` (made if new); `called` (the name shown, when two parts share one: names `Stile` and
  `Stile 2`, both `called` "Stile").
- `hardware`: a piece of hardware placed in the design (`"hardware": "Bar pull"`): drawn, left
  out of the cut list, counted in the shopping list.
- `free_to_move`: true for a solid top held by tabletop buttons or slotted screws, so the wood
  movement check knows it can move.
- `grain`: `length` (the default) or `width`; `cut`: `flat_sawn` or `quartersawn`.
- `paint`: what its **faces** are painted, where that isn't what the part is made of. Paint sits
  in one of two places and they look alike: `material` is the paint on the part, which is how a
  board is walnut, and `paint` is on every one of its faces, which is where an imported model
  keeps it. Entity Info says which, "select all the walnut" tells them apart, and reading a
  drawing back gives back the one it found. Faces painted *differently* say so one at a time,
  on `shape`'s own faces.
- `turn`: `{ "axis": "y", "degrees": -45 }` turns it about that axis through `at` (its lowest
  corner before turning): a brace, a splayed leg. Positive is counter-clockwise looking down the axis.
  A list turns it about each in order, for a compound angle (a leg splayed two ways):
  `[{ "axis": "x", "degrees": 8 }, { "axis": "y", "degrees": -8 }]`.
- `outline`: a part that isn't a plain box, as its outline seen on its face and cut through its
  thickness: points `[x, y]` along its length and width from its box's corner, and
  `{ "arc_to": [x, y], "through": [x, y] }` for a curve from the point before. An apron with a
  curved bottom edge: `[[0, 0], { "arc_to": [24, 0], "through": [12, 2] }, [24, 6], [0, 6]]`; a
  bracket: `[[0, 0], [8, 0], [0, 8]]`. `cutouts` are holes through it, each an outline (a hand hold).
  `size` is still its box; the outline has to fit inside it.
- `reference`: `{ "face": "front", "edge": "bottom", "end": "left" }`, which way its reference
  face, edge and end face once placed (`top`, `bottom`, `front`, `back`, `left`, `right`); the
  build sheets measure from them.
- `copies`: `[{ "name": "Leg 2", "at": [20, 0, 0], "turn": 90 }]` places more of the same part
  (a component: a joint or profile made on one is on all), each turned about z, then put at
  its lowest corner. Joints name each copy. A copy takes the part's tag and paint, or its own
  `tag` and `material` (`""` for a copy of a painted part that isn't painted itself).
- `shape`: a part more shaped than an outline can say (chamfers, a taper in thickness, cuts made
  by hand) keeps its faces here: `{ "faces": [{ "outer": [[x, y, z], ...], "holes": [...] }] }`, in its own frame
  (x along its length, y its width, z its thickness, from its box's corner; each outline wound
  around the face's front). Reading a drawing back writes it, so changing other parts (or moving
  this one) keeps the shape; `size` is then just its box. A face takes a `material` of its own,
  which is how a part painted unevenly is said: `{ "outer": [...], "material": "grey" }`. Where
  every face is painted alike, use the part's `paint` instead and don't repeat it per face.
### profiles

`{ "part": "Top", "profile": "roundover", "size": 0.25, "around": "top" }` rounds over every edge
of the face that faces up; `"along": "length"` instead profiles the four edges running the length
(a chamfered leg). Profiles are `roundover`, `chamfer`, `cove` and `ogee`, made before the joints.
`edges` picks only some: around a face, the sides they're on (`["front", "left"]`: a top rounded
over only where it shows); along a way, the corners, each named by its two sides (`["top front"]`).

### joints

`{ "kind": ..., "part": ..., "into": ..., "options": { ... } }`. Sizes left out are suggested from
the parts, as the app's Joinery panel does.

| kind | part / into | options |
|---|---|---|
| `let_in` (dado, groove or rabbet) | the part let in / the part cut | `depth` (it grows by this: size it to butt) |
| `cut_overlap` | the part kept whole / the part cut where they overlap | |
| `mortise_and_tenon` | the rail (tenon) / the leg or stile (mortise) | `length`, `thickness`, `shoulder`, `fit` |
| `dowels` | either / either | `count`, `diameter`, `depth`, `fit` |
| `biscuits`, `loose_tenons` | either / either | `count`, `fit`, `face_depth`, `end_depth`, `offset`, `spacing`, `centers`, `stops`; loose tenons also take `tenon` (`5x30`, `6x40`, `8x40`, `10x50`, thickness x length in mm; a biscuit's size comes from the stock) |
| `splines` | either / either | |
| `pocket_screws` | the part drilled / the part screwed into | `count`, `screw` (length) |
| `dovetails` | the tails board (a drawer side) / the pins board (the front) | `tails`, `half_blind`, `pin`, `half_pin` (widths where they show: 1/8" pins for a hand-cut look) |
| `box_joint` | either / either (ends meeting at a corner) | `finger` |
| `half_lap` | the top board / the bottom board (crossing) | |
| `angled_mortise_and_tenon` | the turned part (a brace) / the part it meets | `thickness`, `shoulder`, `fit`, `every_copy` |
| `housing` | the turned part / the part it's let into | `every_copy` |

`fit` is a fit allowance: how much roomier the mortise, holes or slots are than what goes in
(1/32" to 1/16"; 0, the default, for a tight fit).

Slot depths are worked out from the stock: two thirds of the way into the face, and for a loose
tenon the rest of its length in the butting part's end, in whole millimeters so a joiner can be
set to them (a biscuit goes in the same depth either way).
Give `face_depth` and `end_depth` to use your own machine's stops instead — the two together have
to hold the tenon — and `offset` (the first slot's center from where the parts start to overlap)
with `spacing` (center to center) to set them out from a reference edge rather than have them
spread evenly across the joint. `centers` places every slot by hand instead, and says how many
there are.

`stops` is the other way round: give it the depths your machine can be set to and the two
mortises become a pair from that list, deep enough between them to hold the tenon -- a Domino
DF 500 is `"stops": [12, 15, 20, 25, 28]`. It is refused when no two of them hold the tenon in
the stock, which is worth knowing before you are standing at the machine.
An angled joint on a part with copies gives that copy a component of its own (the others,
perhaps mirrored, stay as they are); `"every_copy": true` cuts every copy of it instead.

Butt the parts as they'd sit without the joint: a shelf ends at the side's face, a rail at the
leg's face; WoodSketch grows the shelf into the dado and the rail's tenon into the leg.

### templates

Ready-made assemblies, with only the sizes you change:
`{ "kind": "table", "name": "Hall table", "at": [0, 0, 0], "wood": "oak", "sizes": { "width": 48, "depth": 16, "height": 30 } }`.

- `table`: `width`, `depth`, `height`, `leg`, `apron`, `top`, `joints` (`MortiseAndTenon`,
  `PocketScrews`, `Dowels`).
- `cabinet`: `width`, `height`, `depth`, `shelves`, `back` (true/false), `stock`, `adjustable`,
  `joints` (`Dados`, `Biscuits`, `PocketScrews`, `Butt`), `fills` (each opening from the bottom:
  `Open`, `Drawer`, `Doors`, e.g. `["Drawer", "Doors"]`), `fronts` (`Overlay`, `Inset`), `doors`
  (`Slab`, `FrameAndPanel`), `pulls` (`Bar`, `Knob`, `None`), `drawer_joints` (`Dovetails`,
  `BoxJoints`, `Rabbets`), `hinge` (`Left`, `Right`).
- `door`: `width`, `height`, `style` (`FrameAndPanel`, `Slab`), `stile`, `rail`, `panel`
  (thickness), `stock`, `joints` (frame joints). A door on its own, to hang on something that
  isn't a WoodSketch cabinet; the size of the door itself, with nothing taken off for the gap
  round an opening.
- `drawer`: `width`, `height`, `depth`, `joints` (drawer joints), `stock`.
- `face_frame`: `width`, `height`, `stile`, `rail`, `stock`, `middle_rails`, `joints`.

### components

A parametric component: a group that keeps the recipe it was built from, so changing one of its
numbers builds the piece again rather than stretching it.

```json
{
  "units": "in",
  "name": "Shelf unit",
  "components": [
    {
      "name": "Shelf unit",
      "at": [0, 0, 0],
      "recipe": {
        "units": "in",
        "name": "Shelf unit",
        "parameters": [
          { "name": "width", "value": 24 },
          { "name": "thickness", "value": "3/4\"" }
        ],
        "materials": [{ "id": "pine", "library": "Pine" }],
        "parts": [
          { "name": "Shelf", "material": "pine", "at": [0, 0, 0], "size": ["width", 11.25, "thickness"] },
          { "name": "Top", "material": "pine", "at": [0, 0, 12], "size": ["width", 11.25, "thickness"] }
        ]
      }
    }
  ]
}
```

`recipe` is a whole recipe of its own, `parameters` and all, and those parameters are the numbers
someone sees in the Sizes panel. The parts inside belong to that inner recipe, so they are not
written again in the outer one: a drawing read back gives you the component, not its pieces.

Change one of its numbers by editing `recipe.parameters` and building again. A component somebody
has edited by hand refuses to rebuild until told twice, so read it back before you change it.

### groups

`{ "name": "Case", "parts": ["Left side", "Right side"], "component": false }`, made last (joints
are made between parts side by side first). A group's parts can be templates' names too.
Groups and templates take a `tag` too. `"moves": true` marks a group that's a drawer or a door,
so the wood movement check doesn't hold its parts against the case's. A group takes a `material`
of its own: everything inside it with no paint of its own shows that, which is how a whole
assembly is made oak in one go.

To group parts that are already drawn, use `add_group` with their names rather than rebuilding
the recipe: `build` replaces the drawing and lets go of its file, so the app stops following the
changes until you `save` again. `remove` with a group's name takes the group out and leaves its
parts. A part belongs to one group at a time.

### tags

A tag named on a part is made if new. To hide one, or file tags in folders, list them:
`"tags": [{ "name": "Case", "folder": true }, { "name": "Sides", "inside": "Case" }, { "name": "Jigs", "hidden": true }]`.
What's on a hidden tag is in the drawing but not shown, cut or checked (a jig, a wall for
reference, another version).

### loose

Geometry in no group or component, in the drawing's own coordinates: faces nobody has grouped
yet, setting-out lines, an imported wireframe.
`"loose": { "faces": [{ "outer": [[30, 0, 0], [39, 0, 0], [39, 9, 0], [30, 9, 0]], "material": "ply" }], "lines": [[[0, 0, 0], [0, 0, 40]]] }`.
A face's own sides come back with the face, so `lines` is for lines that stand on their own.
You will mostly see this from `open` rather than write it: it is how a drawing read back keeps
what somebody drew and hasn't grouped. **It stays loose**, which means it is not a part and not
a row in the cut list -- group it (`add_group`) if it should be.

A **part** and a **group** take their own `lines` too, for the ones that are inside them: a
part's are in the part's own frame (as `shape` is, and in inches), so every copy of it carries
them, and a group's are where they stand in the drawing (as a part's `at` is). A group may be
nothing but lines -- an imported model's wireframe often is -- and then its `parts` is empty and
the group is made from the lines alone. They are not wood: the cut list measures a part by its
faces, so a line drawn through a board is no part of its thickness.

### guides

Marks on the drawing that aren't part of any solid: guides to lay out against, dimensions, and
text notes. Each is a `kind` and the fields that kind reads.

| `kind`      | reads                  | is                                                    |
|-------------|------------------------|-------------------------------------------------------|
| `line`      | `at`, `along`          | an endless line through `at`, running `along`         |
| `point`     | `at`                   | a guide point                                         |
| `segment`   | `at`, `to`             | a construction line between two points                |
| `dimension` | `at`, `to`, `offset`   | the distance from `at` to `to`, written `offset` away  |
| `text`      | `at`, `offset`, `text` | a note at `at + offset`, with a leader line back to `at` |

`"guides": [{ "kind": "dimension", "at": [0, 0, 0], "to": [24, 0, 0], "offset": [0, -2, 0] }]`
marks the drawing itself. A **part** and a **group** each take their own `guides` too: a part's
are in the part's own frame (as `shape` is), so every copy of it is marked out the same way, and a
group's are where they stand in the drawing (as a part's `at` is).

A dimension says no length: it is measured where it is drawn, so it stays right when the drawing
changes. Marks inside a template or a parametric component can't be carried, and `open` says so.

## A frame-and-panel door

Four frame pieces and a panel let into all four. Size the panel to the **opening**, not to the
grooves: `let_in` grows it 1/4" into each one, so an 11 1/2" x 19 1/2" opening leaves a
12" x 20" panel. Butt the rails between the stiles. Grooving the stiles or the rails first makes
no difference.

```json
{
  "name": "Shaker door",
  "units": "in",
  "materials": [
    { "id": "oak", "library": "White Oak" },
    { "id": "ply", "library": "Plywood" }
  ],
  "parts": [
    { "name": "Left stile", "called": "Stile", "material": "oak", "size": [24, 2.25, 0.75], "at": [0, 0, 0], "length": "z", "width": "x" },
    { "name": "Right stile", "called": "Stile", "material": "oak", "size": [24, 2.25, 0.75], "at": [13.75, 0, 0], "length": "z", "width": "x" },
    { "name": "Bottom rail", "called": "Rail", "material": "oak", "size": [11.5, 2.25, 0.75], "at": [2.25, 0, 0], "length": "x", "width": "z" },
    { "name": "Top rail", "called": "Rail", "material": "oak", "size": [11.5, 2.25, 0.75], "at": [2.25, 0, 21.75], "length": "x", "width": "z" },
    { "name": "Panel", "material": "ply", "size": [19.5, 11.5, 0.25], "at": [2.25, 0.25, 2.25], "length": "z", "width": "x" }
  ],
  "joints": [
    { "kind": "loose_tenons", "part": "Bottom rail", "into": "Left stile" },
    { "kind": "loose_tenons", "part": "Bottom rail", "into": "Right stile" },
    { "kind": "loose_tenons", "part": "Top rail", "into": "Left stile" },
    { "kind": "loose_tenons", "part": "Top rail", "into": "Right stile" },
    { "kind": "let_in", "part": "Panel", "into": "Left stile", "options": { "depth": 0.25 } },
    { "kind": "let_in", "part": "Panel", "into": "Right stile", "options": { "depth": 0.25 } },
    { "kind": "let_in", "part": "Panel", "into": "Bottom rail", "options": { "depth": 0.25 } },
    { "kind": "let_in", "part": "Panel", "into": "Top rail", "options": { "depth": 0.25 } }
  ],
  "groups": [{ "name": "Door", "parts": ["Left stile", "Right stile", "Bottom rail", "Top rail", "Panel"], "moves": true }]
}
```

A 16" x 24" door: two stiles, two rails, a floating panel, four loose tenons and four grooves.
`build_sheets` then gives the frame joints, the grooves and the glue-up in order. A plywood panel
can't move, so for a solid-wood one leave the groove its 1/4" and the panel floats -- `movement`
says if it's held anywhere it shouldn't be.

`cabinet`'s `doors` fills a case opening with one of these; this is how to build one on its own,
to hang on something else or to price on its own.

## Checking your work

- `build` lists every problem, each naming the item: `joints[2] (mortise_and_tenon, Apron into
  Leg): Apron doesn't touch Leg (move one so they meet...)`. Fix those items and build again.
- `summary` gives the overall size, every part with its finished size and the joints. Check the
  overall size is what was asked for and the parts make sense.
- `select` answers "which parts are walnut?" and "what is tagged Carcass?" with the names the
  other tools take (`--tag Rafters`, `--material Walnut`, `--invert` for everything else;
  `Untagged` and `Default` find what was missed). It reaches the whole drawing at any depth,
  which the app's own Select can't: a selection there holds one container's things.
- `movement`: solid wood moves across its grain with the seasons (a 16" cherry top about 3/16").
  A warning means a part is held where it needs to move: let a panel float in grooves (`let_in`
  into a frame's grooves), mark a top `free_to_move` (fastened with buttons), or turn a part.
- `render` shows a picture (`iso`, `top`, `front`, `right`, or any `angle`: `[around, up]` in
  degrees), light or `dark`, with parts picked out by name (`highlight`, at any depth: a template's legs too), to see that
  it looks right. From the command line, `--no-axes` leaves out the red, green and blue axes and
  `--fit 0.9` fills that much of the frame: a picture of the piece by itself rather than a view
  of the model.
- `save` the drawing for the person to open in WoodSketch; `cut_sheet` and `build_sheets` write
  what they take to the shop.

## Working with the app open (watch it change)

Call `save` early, before you start changing things. From then on every edit is written back to
that file as you make it, and the WoodSketch app, which watches the open drawing's file, reloads
it: the person sees each part, joint and profile appear while you work, without opening anything
again. The camera stays where they left it, and each reload is one undo step, so Ctrl+Z walks back
through your changes.

- `open` names the file too, so changing a drawing the person already has follows straight back
  into their window.
- Tell them to save their own edits before asking you for changes. If they have unsaved work when
  your change lands, WoodSketch asks them which to keep rather than overwriting either.
- An edit that doesn't build changes neither the drawing nor the file, so a mistake can't reach
  their window.
- If they change the drawing in WoodSketch and save, your next edit is **refused** rather than
  writing over their work: the file no longer matches what you last wrote. `open` it again to pick
  their changes up and carry on from them, or `save` to that path to replace them on purpose. This
  cuts both ways, so neither of you loses work without being asked.
- A SketchUp `.skp` or a recipe `.json` opened with `open` is a source, not a destination: edits
  are never written back to it. `save` the drawing as a `.woodsketch` file to keep your work (and
  to have the app follow it).

## Setting it up

- WoodSketch installs `woodsketch-cli` beside the app: on Windows
  `%LocalAppData%\WoodSketch\current\woodsketch-cli.exe`; on a Mac inside `WoodSketch.app/Contents/MacOS/`;
  on Linux next to the AppImage's app (or build it: `cargo build --release -p woodsketch-cli`).
- Without the app (a server, CI): each release also has `woodsketch-cli-<version>-<platform>.zip`
  (`win-x64`, `osx-arm64`, `osx-x64`, `linux-x64`) with just the command line, on GitHub
  (github.com/FMastro/woodsketch/releases). Rendering pictures needs a graphics adapter.
- Claude Code: `claude mcp add woodsketch -s user -- "<path to woodsketch-cli>" mcp`. Write the
  path out in full rather than using `%LocalAppData%` or `$HOME`: the shell that expands those
  isn't always the one you're in, and an unexpanded path is stored as written and simply fails to
  start. `-s user` makes it available wherever you open a drawing; without it the server belongs
  to the one folder you ran the command in. Check it with `claude mcp get woodsketch`, which
  prints the path it stored and whether it connected.
- Claude Desktop and other MCP clients: a stdio server with the command `<path to woodsketch-cli>`
  and the argument `mcp`.
