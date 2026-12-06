---
name: woodsketch
description: "Design furniture and woodworking projects in WoodSketch, a 3D modeller for people who build things out of wood. Use when asked to design, draw or model a piece of furniture, a cabinet, a table, a box, a frame or a built-in; to cut joinery (mortise and tenon, dovetails, dados, box joints, half laps, dowels, biscuits, loose tenons, pocket screws); to produce a cut list, a shopping list in real lumber and sheet sizes, cutting diagrams or build sheets; to check wood movement across the grain; or to open, change or render an existing .woodsketch drawing or a SketchUp .skp model. Needs WoodSketch installed on the machine."
---

# Designing in WoodSketch

WoodSketch is a desktop 3D modeller for woodworking. You describe a piece as a **project recipe**
(JSON) and WoodSketch builds a real drawing from it: boards cut from actual stock sizes, joinery
cut where parts meet, a cut list with what to buy, cutting diagrams, build sheets for the shop,
and a wood movement check. The person opens the drawing in the app and carries on by hand.

Everything here runs on the person's own computer through `woodsketch-cli`, the command-line
program that WoodSketch's installer puts beside the app. Nothing is uploaded.

## First: find the program

Run the first of these that works, and use that path for everything after:

| Where | Path |
|---|---|
| Set by the person | `$WOODSKETCH_CLI` / `%WOODSKETCH_CLI%`, if it is set |
| Windows | `%LOCALAPPDATA%\WoodSketch\current\woodsketch-cli.exe` |
| macOS | `/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli` |
| Linux | `/usr/bin/woodsketch-cli` |
| Anywhere | `woodsketch-cli` on the `PATH` |

If none of them answers, stop and say so: WoodSketch is not installed, and it is a free download
from <https://woodsketch.net>. Do not try to install it yourself.

## How to write a recipe

**Read `woodsketch-cli guide` before writing your first recipe.** It is the full format with
worked examples, it is kept in step with the program that reads it, and it is far more exact than
anything you remember. `woodsketch-cli schema` gives the same thing as a JSON Schema.

The shape, in one breath: a recipe names its `units`, a few `materials`, optional `parameters`
(named numbers the rest is worked out from, with arithmetic like `"width - 2*stile"`), then
`parts` as boxes placed from their lowest corner, `joints` between them, and optionally
`templates`, `groups`, `copies` and `profiles`.

## The commands

```
build <recipe.json> [-o drawing.woodsketch]   build a drawing from a recipe
summary <drawing>                             size, parts, joints, movement warnings
recipe <drawing> [-o recipe.json]             read a drawing back as a recipe, to change it
schema [-o recipe.schema.json]                the recipe format as a JSON Schema
guide                                         how to write a recipe
select <drawing> [--tag T] [--material M] [--invert]
cutlist <drawing> [--csv]                     the cut list
cutsheet <drawing> -o sheet.html              printable: parts, what to buy, diagrams
buildsheets <drawing> -o sheets.html          a page per part, then how it goes together
movement <drawing>                            the wood movement check
export <drawing> -o out.obj|out.stl [--mm]    3D model for other programs
export <drawing> -o out.dxf|out.svg [--mm]    each part flat for CNC
render <drawing> -o view.png [--view iso|top|front|right] [--angle 30,20]
       [--size 1200x800] [--dark] [--no-axes] [--fit 0.9] [--highlight 'Part name']...
```

A `<drawing>` is a `.woodsketch` file, a recipe `.json`, or a SketchUp 2021+ `.skp` model.

## The loop to work in

1. Write the recipe to a file.
2. `build` it. The build reports every problem by item, so read what it says rather than assuming
   it worked.
3. `summary` to check the size, the part count and any movement warning.
4. `render` it and **look at the picture.** A recipe that builds happily can still be wrong in a
   way only a picture shows.
5. Show the person, change the recipe, build again.

To change a drawing that already exists, `recipe` it back to JSON first, edit that, and `build`
it again. That is also how you work on a SketchUp model.

## Two things to be careful about

**The person may have the drawing open in the app.** WoodSketch watches the file and reloads when
it changes, which is what lets them watch you work. It also means writing over a drawing they
have just edited by hand destroys that edit. Before you overwrite an existing drawing, say what
you are about to do and let them answer. When in doubt, build to a new file.

**Reading a drawing back as a recipe can lose things.** A recipe describes a piece of furniture
well and an imported model of a whole building badly: bare edges with no faces, marks inside a
template, and paint laid on individual faces may not survive the round trip. So after
`recipe` on a drawing you did not build yourself, build the recipe to a *new* file and compare
`summary` output with the original before you overwrite anything. If the numbers moved, say so
and stop.

## Finishing up

Hand back the `.woodsketch` file and tell the person to open it. For something they are taking to
the shop, offer `cutsheet` (what to buy and how to cut it) and `buildsheets` (a page per part and
the assembly order). For a picture to look at, `render`.

## More

- Full recipe format and worked examples: `woodsketch-cli guide`
- The app's own User Guide: <https://woodsketch.net/help>
- Problems and ideas: <https://github.com/FMastro/woodsketch/issues>
