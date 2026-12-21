# Bringing in a CAD plan

A plan from a client, a shop drawing somebody else made, a survey of the room the cabinet has to
fit: these arrive as CAD files, and **File > Import CAD Drawing...** reads them into the drawing
you already have, where you clicked nothing and nothing moved.

## What arrives

The linework the plan is drawn with: lines, polylines of both kinds, arcs and circles. Curved
polyline segments come in as the arcs they are rather than as the straight lines between their
ends. A 3D model written as faces arrives as those faces.

**The symbols the plan repeats come in as components.** A CAD drawing keeps a door, a window, a WC
or a chair in a block and places it everywhere it is needed, which is most of what is on a real
plan. Each block becomes one component, and each place it was put becomes one of it, turned and
sized the way the plan has it. So the twenty doors in a house are twenty placements of one door:
change the component and all twenty change, exactly as a component you drew yourself would.
Where one insert stands for a whole grid of a symbol, a run of studs or a row of windows, the grid
comes in as the rows and columns it is.

**Each layer becomes a group with a tag of its own**, named after the layer. So a plan drawn the
usual way comes apart the way the person drew it: hide the Dimensions tag, show the Walls tag,
work on one and leave the rest alone. Geometry that was on the CAD default layer has no layer
anybody chose, so it comes in under the file's own name and carries no tag.

**What the plan says about itself comes too.** Its text and its dimensions arrive as notes and
marks, on the layers they were drawn on, so the Dimensions layer can be put away with everything
else. A dimension is measured where it stands rather than carrying a number written into the file,
which is the same way the Dimensions tool works here: push a wall and the figure follows.

**A closed outline arrives as a face.** This is the part worth knowing, because it is what makes
an imported plan something to build from rather than a picture to trace over. The linework is read
in the same way the Line tool draws it, so an outline that closes becomes a face, and a line
crossing another splits it. Push/Pull a room's outline and you have its walls. Push/Pull a part
drawn flat and you have the part.

## Units

A CAD file usually says what its numbers mean, and WoodSketch reads it. Where the file says
nothing, or says it is unitless, which plenty of programs write, the numbers are read in whatever
units the drawing is in.

So **check the overall size against something you know** before you build on it. If a 4-foot
cabinet arrives 4 inches wide, the file said nothing and the drawing was in the other units. Undo,
switch units under View, and import it again.

## What doesn't arrive, and how you will know

WoodSketch says so. After an import it names what it could not read and how many of each there
were, rather than leaving you to notice later that half the plan is missing.

The ones to expect are **splines and ellipses**, which are not read yet, and the dimensions that
are not a plain measurement between two points: an angle, a radius, a diameter. A dimension here
always measures between its own two points, so there is nothing for those to become. The same
goes for a dimension drawn at a fixed angle across a pair of points that do not lie along it,
which in CAD reads as the distance one way rather than the distance between them: rather than
arrive carrying a figure nobody drew, it is named with the rest. A symbol whose block the file is
missing is named too, since a door that did not arrive is worth more than a silence.

## DWG files

WoodSketch reads DXF and not DWG. DWG is a closed format, and the libraries that read it carry
licences WoodSketch cannot use. Every CAD program writes DXF, so open the file in whatever made it
and save a copy as DXF. In AutoCAD that is Save As with DXF chosen as the type; other programs put
it under Export.

## A plan as geometry, or a plan as a picture

Two different things, and both are useful.

Import a CAD drawing when you want the plan's **geometry**: real lines at real sizes, to snap to,
measure from and push into parts.

[Build over a reference image](reference-image.md) when all you have is a **picture** of the plan,
a photo, a scan, a screenshot. Nothing in a picture can be snapped to, but you can trace it, and
tracing a scanned plan is often faster than chasing the CAD file down.
