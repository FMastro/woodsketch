# Building over a photo or a plan

A reference image is a picture brought into the drawing to build over: a photo of the piece you
are copying, a scanned plan, a sketch on squared paper, a screenshot of a drawing someone sent
you. You put it in the model at a size you know, and draw on top of it.

## Bring it in

**File > Import Reference Image...** takes a PNG or a JPEG. You then put it down by two corners,
the way you draw a rectangle: click where one corner goes, move the pointer, and click the
opposite corner. The picture keeps its own proportions as you drag, so you are choosing how big
it is and not what shape it is; hold `Shift` if you do want to stretch it out of shape.

**If you know how wide it should be, type it.** Click the first corner, then type `8'` (or
`2400mm`, or `36"`) and press `Enter`: the height follows from the picture, and the plan arrives
at the size it really is with nothing left to scale. That is the whole reason to place it this
way, and it is what you will do with any drawing that carries a dimension.

`Esc` before the second click gives the import up and leaves nothing behind, and one `Ctrl+Z`
after it takes the picture out again.

The file travels inside the drawing, so the drawing grows by the size of the picture. A photo
straight off a phone is several megabytes; saving one that has been cropped and scaled down is
kinder to the file, and nothing on screen will look any different.

## Scaling a photo afterwards

A photograph is the case where you *can't* type a width, because nothing in a photo says how big
what it shows is. Drag it out to roughly the right size, then give it a real one:

1. Measure a length in the picture you know for certain — a door's width, a shelf's span, the
   rule you laid in the photo before you took it.
2. Select the image and press `S` for **Scale**. Drag a corner grip, and while dragging type the
   finished size (`36"`, `900mm`) and press `Enter`.
3. Check it with the **Tape Measure** (`T`) across the same two points. If it reads what you
   measured, everything you draw over the picture is to scale.

A photo taken at an angle is in perspective, so only lengths square to the camera come out right
— one scaled dimension is a reliable guide near that dimension and a rough one further away.
A plan or an elevation, photographed or scanned square on, is good everywhere.

## Working over it

The image is a group, so it does what every other group does: **Move** and **Rotate** put it where
you want it (turn it upright about red or green for an elevation), the Outliner lists it by the
file's name, and it takes a tag.

Two habits worth having:

- **Lock it** (`Edit > Lock`) once it is scaled and placed. It stays visible and you can still
  snap to it, but nothing you drag will move it by accident — which is the usual way a carefully
  scaled picture stops being to scale.
- **Give it its own tag**, so the Tags panel can take it off the screen when you want to look at
  the model alone, and bring it back when you need it again.

Its rectangle is ordinary geometry, so the drawing tools snap to the picture's corners and edges,
and anything you draw lands in front of it. It is not stock: a reference image is left out of the
cut list, the cutting diagrams, the wood movement check and the build sheets.

## What it is not

This is a picture on a plane, not a solved camera: WoodSketch has nothing like SketchUp's *Match
Photo*, which works out where a camera stood from the vanishing lines in a photograph so you can
trace a building in three dimensions. Scaling one known dimension covers the woodworking case —
copying a piece from a photo of it, or building from a plan — and needs nothing explained.
