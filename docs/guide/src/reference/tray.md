# The tray panels

<!-- Written by crates/ui-egui/tests/guide.rs from the app itself. Don't edit it by hand:
     change the app and run `cargo test -p woodsketch-ui-egui --test guide`, which rewrites it. -->

The strip down the right-hand side. Each panel is folded by its header, closed by the ✕,
and opened again from **Window > Default Tray** -- which also forces one always on or
always off, where the usual behaviour is to appear when it has something to work on.

The `?` on a panel's header opens its section here.

## <span id="panel-board"></span>Board

<figure class="ws-panel">
<img class="light" src="../images/panels/board-light.png" alt="The Board panel" loading="lazy">
<img class="dark" src="../images/panels/board-dark.png" alt="" loading="lazy">
</figure>

The stock the Board tool draws in.

**Material** lists the drawing's own woods first, then the library's -- picking one from the library adds it to the drawing. **Stock** is the standard size that material comes in: a thickness for boards and sheets, a section like 2x4 for lumber. Lumber also chooses whether it lies flat or on edge.

## <span id="panel-entity-info"></span>Entity Info

<figure class="ws-panel">
<img class="light" src="../images/panels/entity-info-light.png" alt="The Entity Info panel" loading="lazy">
<img class="dark" src="../images/panels/entity-info-dark.png" alt="" loading="lazy">
</figure>

Everything one part knows about itself.

**Name**, **Tag** and **Material** stand at the top: what the part is called, what it belongs to, what it is made of. The name is what the cut list, the diagrams and the build sheets will call it, and parts sharing a name, material and size are counted together. Past a handful of tags or materials, either picker opens with a box already taking the keyboard: type a few letters instead of scrolling, and `Enter` takes the first match.

Under **Part**: **Size** and **Stock** say what it is cut from, and where no standard stock will do, what is wrong with it. **Grain** runs along the part's longest side unless you say otherwise, and decides both which way it moves and how it is laid out on the stock. **Cut** is flat-sawn or quartersawn, which chooses how far it moves; unset means flat-sawn, the worse case. **Glue up** splits a part too wide to buy into boards.

Under **Marks and movement**: **Reference** picks the face, edge and end every cut on the build sheet is measured from -- **Pick** then takes the surface you click. **Free to move** says a solid-wood part is fastened in a way that still lets it swell and shrink -- a top on buttons, figure-8 fasteners or screws in slotted holes -- so the wood movement check lists it as allowed to move rather than as a conflict.

Under the line are the part's joints and profiles, and for a group nobody has given sizes to, **Give it sizes you can change**: it reads what the group is made of, and the Sizes panel then lists its sizes, where changing one builds the piece again at that size rather than stretching it.

## <span id="panel-joinery"></span>Joinery

<figure class="ws-panel">
<img class="light" src="../images/panels/joinery-light.png" alt="The Joinery panel" loading="lazy">
<img class="dark" src="../images/panels/joinery-dark.png" alt="" loading="lazy">
</figure>

The joints two selected parts can have, and the sizes to cut them at.

> **Needs a selection.** Select two parts that touch, to joint them.

The picker offers only what suits how the two parts actually sit, and says how to place them when none fits. Below it are that joint's own sizes -- a dado's depth, a tenon's length and thickness, a dovetail's pins, how many dowels -- and a **fit** allowance where the joint has one. **Make** cuts both parts in one undo step; afterwards **Change** re-opens the sizes and **Remove** rebuilds the parts without the joint.

## <span id="panel-template-sizes"></span>Sizes

<figure class="ws-panel">
<img class="light" src="../images/panels/template-sizes-light.png" alt="The Sizes panel" loading="lazy">
<img class="dark" src="../images/panels/template-sizes-dark.png" alt="" loading="lazy">
</figure>

The numbers a template or parametric component was built from.

> **Needs a selection.** Select something made from a template or built from a recipe, to change its sizes.

Change one and the piece is **built again** at that size rather than stretched, so its joints, shelves and openings are remade to suit. A cabinet offers its width, height, depth, stock thickness, shelves, back, case joints and what fills each opening; a table its top and leg sizes. A component you made parametric shows the numbers you gave it. **Change size** applies them.

## <span id="panel-edge-profile"></span>Edge Profile

<figure class="ws-panel">
<img class="light" src="../images/panels/edge-profile-light.png" alt="The Edge Profile panel" loading="lazy">
<img class="dark" src="../images/panels/edge-profile-dark.png" alt="" loading="lazy">
</figure>

A moulded edge on the selected part.

> **Needs a selection.** Select one part, to profile its edges.

Pick the edges by **where they face** -- Top, Front, and so on -- then the **profile** and its **size**. The part's geometry is rebuilt with it in one undo step, and the profile is recorded, so it appears as a step on the build sheet and can be taken off again.

## <span id="panel-templates"></span>Templates

<figure class="ws-panel">
<img class="light" src="../images/panels/templates-light.png" alt="The Templates panel" loading="lazy">
<img class="dark" src="../images/panels/templates-dark.png" alt="" loading="lazy">
</figure>

A whole cabinet, door, drawer, face frame or table from a few sizes.

Choose the kind, set its sizes and joints, and the piece is **carried on the cursor** until you click to put it down -- `Esc` throws the whole thing away. It starts folded, because it is something you go looking for rather than read while working.

## <span id="panel-materials"></span>Materials

<figure class="ws-panel">
<img class="light" src="../images/panels/materials-light.png" alt="The Materials panel" loading="lazy">
<img class="dark" src="../images/panels/materials-dark.png" alt="" loading="lazy">
</figure>

The drawing's materials, and the library to add from.

Click one to paint with it. The **+** adds from the library or makes a new one. The editor below sets the name and colour, and the things cut lists need: the **type** (solid wood, sheet good, lumber, hardware or other), whether it has **grain**, and the **stock sizes** it is sold in, which override the drawing's defaults for that material. Solid wood and lumber also carry how far the species moves, which *Moves like* can borrow from a species you name. Right-click a row for **Select All with This Material**, which picks up everything painted with it -- all the walnut -- in whatever you have open; hold Shift and it adds to the selection instead, so two materials can be gathered one at a time.

## <span id="panel-tags"></span>Tags

<figure class="ws-panel">
<img class="light" src="../images/panels/tags-light.png" alt="The Tags panel" loading="lazy">
<img class="dark" src="../images/panels/tags-dark.png" alt="" loading="lazy">
</figure>

Tags and tag folders, and what is hidden.

Tags go on groups and components only, never on loose geometry. Hiding a tag drops its parts out of the drawing entirely -- not drawn, not picked, not snapped to, not in the cut list. Rows fold into **folders**; drag a row onto a folder to move it, or onto Untagged to bring it back to the top. A folder you fold shut **stays shut**: the drawing opens with its tag tree the shape you left it in, so a deep tree is set up once rather than every time. The two buttons in the header open or fold every folder at once. A tag shows only if it and every folder around it are showing. Right-click a row for **Select All Tagged**, which picks up everything carrying it -- every rafter, every door -- and on a folder means every tag inside it. Right-click Untagged the same way to find what you have not tagged yet. The drawing's own right-click menu has **Select All with Same Tag** for whatever is selected.

## <span id="panel-outliner"></span>Outliner

<figure class="ws-panel">
<img class="light" src="../images/panels/outliner-light.png" alt="The Outliner panel" loading="lazy">
<img class="dark" src="../images/panels/outliner-dark.png" alt="" loading="lazy">
</figure>

The whole drawing as a tree.

Groups and components nested as they really are. Clicking a part opens the group it is in and selects it, which is the quickest way into something buried. Parts still needing a material are flagged here. Past a few of them a box at the top narrows the tree to what you type: a match keeps the groups it is inside, and they open while you are searching.

## <span id="panel-shadows"></span>Shadows

<figure class="ws-panel">
<img class="light" src="../images/panels/shadows-light.png" alt="The Shadows panel" loading="lazy">
<img class="dark" src="../images/panels/shadows-dark.png" alt="" loading="lazy">
</figure>

Where the sun stands, and the shadows it throws.

**Display shadows** casts them; **Use sun for shading** lights the drawing from where the sun is without casting any, which is cheaper on a big drawing and is switched on anyway whenever shadows are. **Time** and **Date** move the sun, and the line under them says where it has got to, so a shadow you cannot see is told apart from a panel that is not working.

**Light** and **Dark** are how bright the lit side is and how dark the shadowed side; the dark end deliberately stops short of black, a face nobody can read the colour of having stopped saying anything. **On faces** lets faces shade each other and is the part worth turning off on a big drawing; **On ground** throws the piece's shadow onto the ground plane at z = 0.

**Where on the earth** is the latitude, longitude and time zone the sun is worked out for. SketchUp keeps these in Model Info; they are here because the latitude is what decides how high the sun ever gets, and a midsummer noon in Oslo is nothing like one in Lisbon. There is no map and no address lookup: that would mean a tile server, a network call and your whereabouts sent to it, for two numbers you can type.

All of it is saved with the drawing, so a piece opens in the light you left it in. Moving the sun is not an edit: it starts no undo step and leaves no `*` in the title.
