//! Build sheets: a printable web page with one sheet per part, for the shop. Each has the part's
//! name, cut-list letter and count, material and stock, finished size and grain; three
//! dimensioned views (face, edge, end) drawn to scale, showing its joints and profiles; and the
//! steps in shop order (mill to size, joinery, profiles, sand). It says what to make, not how
//! to set up a machine.

use std::collections::BTreeMap;
use std::fmt::Write;

use glam::{DMat3, DVec2, DVec3};

use woodsketch_i18n::t;

use crate::cutlist::{CutList, Part};
use crate::cutplan::match_stock;
use crate::joinery::JointKind;
use crate::units::format_length;
use crate::{Container, DefinitionId, Model, Scene};

/// Escape text for HTML element content.
pub(crate) fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A part to make: one definition with faces, however many copies (and other definitions shaped
/// the same, or mirror images of it, as a drawer's left and right sides).
pub(crate) struct Sheet {
    pub(crate) definition: DefinitionId,
    pub(crate) count: usize,
    /// How many of `count` are mirror images.
    pub(crate) mirrored: usize,
    pub(crate) material: Option<crate::MaterialId>,
    /// How much each of its own axes is stretched (copies' scale).
    pub(crate) scale: DVec3,
    /// Other designs of the same part sharing this sheet, drawn as this one.
    pub(crate) others: Vec<Shared>,
}

/// Another design sharing a sheet: the same part modelled its own way round.
pub(crate) struct Shared {
    pub(crate) definition: DefinitionId,
    /// Its own copies' stretch, as `Sheet::scale` is: it has to be measured in its own right,
    /// since the two are the same size only once each is measured along its own axes.
    pub(crate) scale: DVec3,
    /// Which of the drawn part's own axes (0 length, 1 width, 2 thickness) it runs the other way
    /// along. An odd number of them makes it the mirror image rather than the same part turned.
    pub(crate) flips: u32,
}

fn collect(scene: &Scene, container: &Container, inherited: Option<crate::MaterialId>, linear: DMat3, found: &mut BTreeMap<DefinitionId, Sheet>) {
    for (_, instance) in container.instances() {
        if !scene.is_visible(instance) {
            continue;
        }
        let Some(def) = scene.definition(instance.definition) else { continue };
        let material = instance.material.or(inherited);
        let linear = linear * instance.transform.matrix3;
        if def.container.model.faces().next().is_some() {
            let material = material.or_else(|| def.container.model.faces().find_map(|(_, f)| f.material));
            let scale = DVec3::from_array([0, 1, 2].map(|i| (linear * DVec3::AXES[i]).length()));
            let sheet = found.entry(instance.definition).or_insert(Sheet {
                definition: instance.definition,
                count: 0,
                mirrored: 0,
                material,
                scale,
                others: Vec::new(),
            });
            sheet.count += 1;
            // A copy placed mirrored (scaled by -1) is the other hand.
            if linear.determinant() < 0.0 {
                sheet.mirrored += 1;
            }
        }
        collect(scene, &def.container, material, linear, found);
    }
}

/// The build sheets for the drawing, one per part, in cut-list order.
pub fn to_html(scene: &Scene, list: &CutList, title: &str) -> String {
    let mut html = String::new();
    let _ = write!(
        html,
        r#"<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8"><title>{title}</title>
<style>
body {{ font: 13px/1.45 system-ui, sans-serif; color: #222; margin: 24px; }}
h1 {{ font-size: 20px; margin: 0 0 4px; }}
h2 {{ font-size: 18px; margin: 0 0 2px; }}
.label {{ display: inline-block; min-width: 22px; padding: 0 6px; margin-right: 6px; border: 2px solid #222; border-radius: 4px; text-align: center; }}
.meta {{ color: #555; margin-bottom: 10px; }}
.hand {{ margin-top: -6px; }}
.sheet {{ margin-bottom: 36px; }}
.facts td {{ padding: 1px 12px 1px 0; vertical-align: top; }}
.facts td:first-child {{ color: #666; }}
.cuts {{ border-collapse: collapse; margin: 4px 0 8px; }}
.cuts th, .cuts td {{ border: 1px solid #ccc; padding: 2px 8px; text-align: left; vertical-align: top; }}
.joints {{ border-collapse: collapse; margin: 4px 0 10px; }}
.joints th {{ text-align: left; padding: 6px 10px 1px 0; border-bottom: 1px solid #ddd; font-weight: 600; }}
.joints td {{ padding: 1px 12px 1px 0; vertical-align: top; }}
.joints td:first-child {{ color: #666; white-space: nowrap; min-width: 18px; }}
ol {{ margin: 6px 0 0 20px; padding: 0; }}
li {{ margin: 2px 0; }}
svg {{ display: block; margin: 10px 0; }}
svg text {{ font: 11px system-ui, sans-serif; fill: #333; }}
@media print {{ .sheet {{ page-break-after: always; }} .noprint {{ display: none; }} body {{ margin: 0; }} }}
</style></head><body>
<h1>{title}</h1>
<p class="meta noprint"><button onclick="window.print()">{print}</button> {about}</p>
"#,
        lang = esc(&woodsketch_i18n::language()),
        title = esc(title),
        print = esc(&t!("sheet-print")),
        about = esc(&t!("buildsheet-about"))
    );

    let sheets = sheets(scene, list);
    if sheets.is_empty() {
        let _ = write!(html, "<p>{}</p>", esc(&t!("sheet-no-parts")));
    }
    let mut anchored: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for (label, sheet, row) in &sheets {
        let first = anchored.insert(label.as_str());
        write_sheet(&mut html, scene, sheet, label, *row, first);
    }
    // Then putting it together: each assembly, sub-assemblies first.
    for assembly in crate::assembly::assemblies(scene, list) {
        let _ = write!(html, "<section class=\"sheet assembly\"><h2>{}</h2>", esc(&t!("buildsheet-assemble", "what" => assembly.name.as_str())));
        html.push_str(&assembly.svg);
        html.push_str("<ol>");
        for step in &assembly.steps {
            let _ = write!(html, "<li>{}", esc(&step.text));
            if let Some(svg) = &step.picture {
                let _ = write!(html, "<div class=\"step-picture\">{svg}</div>");
            }
            write_joints(&mut html, &step.joints, &anchored);
            html.push_str("</li>");
        }
        html.push_str(
            "</ol></section>
",
        );
    }
    html.push_str("</body></html>\n");
    html
}

/// The joints a step makes, written under it: each one from both sides, saying what is cut in each
/// part and where, measured from that part's own reference face, edge and end. This is the point of
/// the staged sequence -- the layout to mark out is read off the model at the step it is cut, so a
/// mortise on the page can't disagree with the one in the drawing. The letters link to the sheets
/// the same cuts are drawn on.
fn write_joints(html: &mut String, joints: &[crate::assembly::JointAtStep], anchored: &std::collections::BTreeSet<&str>) {
    if joints.is_empty() {
        return;
    }
    html.push_str("<table class=\"joints\">");
    for joint in joints {
        let sizes = if joint.detail.is_empty() { String::new() } else { format!(" <span class=\"meta\">({})</span>", esc(&joint.detail)) };
        let _ = write!(html, "<tr><th colspan=\"3\">{}{sizes}</th></tr>", esc(&joint.kind));
        for part in &joint.parts {
            let letter = match &part.label {
                Some(label) if anchored.contains(label.as_str()) => format!(r##"<a href="#sheet-{0}">{0}</a>"##, esc(label)),
                Some(label) => esc(label),
                None => String::new(),
            };
            let _ = write!(
                html,
                "<tr><td>{letter}</td><td>{}: {}</td><td>{}</td></tr>",
                esc(&part.part),
                esc(&part.cut),
                part.place.as_deref().map_or_else(String::new, esc)
            );
        }
    }
    html.push_str("</table>");
}

/// The parts to make, one per design, in cut-list order with their letters (and cut-list rows).
/// Only what's made in the shop: not flat things (no row) or parts of metal, glass and such
/// (material type Other).
pub(crate) fn sheets<'a>(scene: &Scene, list: &'a CutList) -> Vec<(String, Sheet, Option<&'a Part>)> {
    let mut found = BTreeMap::new();
    collect(scene, &scene.root, None, DMat3::IDENTITY, &mut found);
    let not_wood = |sheet: &Sheet| {
        sheet.material.and_then(|m| scene.material(m)).is_some_and(|m| matches!(m.kind, crate::MaterialKind::Other | crate::MaterialKind::Hardware))
    };
    let mut sheets: Vec<(String, Sheet, Option<&Part>)> = Vec::new();
    for sheet in found.into_values().filter(|sheet| !not_wood(sheet)) {
        let Some(row) = row_for(scene, list, &sheet) else { continue };
        // Another design with the same name, row and shape (or its mirror image) is the same
        // part: one sheet, counted together.
        let name = scene.definition(sheet.definition).map(|d| d.name.as_str());
        let same = sheets.iter_mut().find_map(|(label, kept, _)| {
            if *label != row.label || scene.definition(kept.definition).map(|d| d.name.as_str()) != name {
                return None;
            }
            same_shape(scene, kept, &sheet).map(|flips| (kept, flips))
        });
        match same {
            Some((kept, flips)) => {
                let mirrored = flips.count_ones() % 2 == 1;
                kept.count += sheet.count;
                kept.mirrored += if mirrored { sheet.count - sheet.mirrored } else { sheet.mirrored };
                kept.others.push(Shared { definition: sheet.definition, scale: sheet.scale, flips });
            }
            None => sheets.push((row.label.clone(), sheet, Some(row))),
        }
    }
    // Cut-list order: by the letter of the row each part falls in.
    sheets.sort_by(|a, b| (a.0.len(), &a.0).cmp(&(b.0.len(), &b.0)));
    sheets
}

/// Whether two parts are the same shape, and how the second lies on the first: `Some(flips)`, a
/// bit per axis of the first's own length, width and thickness that the second runs the other way
/// along, or `None` where they are different parts. An even number of flips is the same part
/// turned, an odd number its mirror image (a left and a right). Compared along each one's length,
/// width and thickness from its corner, every way it can be turned end for end or flipped.
fn same_shape(scene: &Scene, a: &Sheet, b: &Sheet) -> Option<u32> {
    // Each part's faces as triangles in its own axes (length, width, thickness) from its corner,
    // and its size.
    let triangles = |sheet: &Sheet| -> Option<(Vec<[DVec3; 3]>, DVec3)> {
        let def = scene.definition(sheet.definition)?;
        let model = &def.container.model;
        let extents = crate::part::extents(def, DMat3::from_diagonal(sheet.scale))?;
        let axes = crate::part::axes(extents, &def.part);
        let (lo, _) = model.bounds()?;
        let local = |p: DVec3| {
            let p = (p - lo) * sheet.scale;
            DVec3::new(p[axes[0]], p[axes[1]], p[axes[2]])
        };
        let triangles = model.faces().flat_map(|(_, f)| model.triangulate(f)).map(|t| t.map(local)).collect();
        Some((triangles, DVec3::new(extents[axes[0]], extents[axes[1]], extents[axes[2]])))
    };
    let (ta, size) = triangles(a)?;
    let (tb, size_b) = triangles(b)?;
    if (size - size_b).abs().max_element() > 1e-3 {
        return None;
    }
    let want = surface(&ta);
    // Flip any of the three directions (end for end, edge for edge, face for face): an even number
    // of flips is the part turned over, an odd number its mirror image.
    let mut found = None;
    for flips in 0..8u32 {
        let flip = |p: DVec3| DVec3::from_array([0, 1, 2].map(|i| if flips & (1 << i) != 0 { size[i] - p[i] } else { p[i] }));
        let have = surface(&tb.iter().map(|t| t.map(flip)).collect::<Vec<_>>());
        let alike = have.len() == want.len() && have.iter().all(|(k, area)| want.get(k).is_some_and(|w| (w - area).abs() < 1e-3 * w.max(1.0)));
        if alike {
            if flips.count_ones() % 2 == 0 {
                // The same part turned: nothing reverses, so prefer it over a mirror match.
                return Some(flips);
            }
            found = Some(flips);
        }
    }
    found
}

/// How much surface lies on each plane (its normal either way, and where it is): the same for
/// two parts of one shape however their faces are split up (an extra seam, a leftover point on an
/// edge).
fn surface(triangles: &[[DVec3; 3]]) -> BTreeMap<[i64; 4], f64> {
    let mut planes = BTreeMap::new();
    for [a, b, c] in triangles {
        let cross = (*b - *a).cross(*c - *a);
        let area = cross.length() / 2.0;
        let Some(mut n) = cross.try_normalize().filter(|_| area > 1e-9) else { continue };
        // One key per plane, whichever way it faces (a mirror image reverses the winding).
        if n.x < -1e-9 || (n.x.abs() <= 1e-9 && (n.y < -1e-9 || (n.y.abs() <= 1e-9 && n.z < 0.0))) {
            n = -n;
        }
        let key = [n.x, n.y, n.z, n.dot(*a)].map(|v| (v * 1000.0).round() as i64);
        *planes.entry(key).or_insert(0.0) += area;
    }
    planes
}

/// The cut-list row a part falls in (same material and size).
fn row_for<'a>(scene: &Scene, list: &'a CutList, sheet: &Sheet) -> Option<&'a Part> {
    let def = scene.definition(sheet.definition)?;
    let [length, width, thickness] = crate::part::size(crate::part::extents(def, DMat3::from_diagonal(sheet.scale))?, &def.part);
    let close = |a: f64, b: f64| (a - b).abs() < 1.0 / 64.0;
    list.materials
        .iter()
        .filter(|m| m.material == sheet.material)
        .flat_map(|m| &m.parts)
        .find(|p| close(p.length, length) && close(p.width, width) && close(p.thickness, thickness))
}

/// One part's sheet. `anchor`: this sheet is the one the assembly steps' letters link to (two
/// cut-list rows can share a letter, so only the first takes it).
fn write_sheet(html: &mut String, scene: &Scene, sheet: &Sheet, label: &str, row: Option<&Part>, anchor: bool) {
    let Some(def) = scene.definition(sheet.definition) else { return };
    let Some(extents) = crate::part::extents(def, DMat3::from_diagonal(sheet.scale)) else { return };
    let axes = crate::part::axes(extents, &def.part);
    let [length, width, thickness] = axes.map(|i| extents[i]);
    let material = sheet.material.and_then(|m| scene.material(m));

    // The letter badge is where a step's joint sends you, so the anchor goes on it.
    let id = if anchor { format!(r#" id="sheet-{}""#, esc(label)) } else { String::new() };
    let _ = write!(
        html,
        r#"<section class="sheet"><h2><span class="label"{id}>{}</span>{}</h2>
<div class="meta">{}</div>
"#,
        esc(label),
        esc(&def.name),
        esc(&match (sheet.count, sheet.mirrored) {
            (1, _) => t!("buildsheet-make-one"),
            (n, 0) => t!("buildsheet-make-alike", "count" => n),
            (2, 1) => t!("buildsheet-make-a-pair"),
            (n, m) => t!("buildsheet-make-some-mirrored", "count" => n, "one-way" => n - m, "mirrored" => m),
        })
    );
    // Two designs of one part can be drawn their own way round, and only one of them is on the
    // page: say what reverses for the other, or a step about it reads as if it disagreed.
    if let Some(note) = other_hand(scene, sheet) {
        let _ = writeln!(html, r#"<div class="meta hand">{}</div>"#, esc(&note));
    }
    html.push_str("<table class=\"facts\">\n");
    let size = format!("{} x {} x {}", format_length(length), format_length(width), format_length(thickness));
    let _ = writeln!(
        html,
        "<tr><td>{}</td><td>{} <span class=\"meta\">({})</span></td></tr>",
        esc(&t!("buildsheet-finished-size")),
        esc(&size),
        esc(&t!("buildsheet-l-w-t"))
    );
    let stock = material.map_or_else(
        || t!("buildsheet-no-material"),
        |m| {
            let part = Part { count: 1, length, width, thickness, ..Part::default() };
            match match_stock(&part, m.kind, &m.standard) {
                Ok(stock) => format!("{}, {}", m.name, stock.name),
                Err(_) => m.name.clone(),
            }
        },
    );
    let _ = writeln!(html, "<tr><td>{}</td><td>{}</td></tr>", esc(&t!("buildsheet-material")), esc(&stock));
    let grain = match def.part.cut {
        crate::part::Cut::Unknown => t!("buildsheet-along-the-length"),
        c => t!("buildsheet-along-the-length-cut", "cut" => c.said_lower()),
    };
    let _ = writeln!(html, "<tr><td>{}</td><td>{}</td></tr>", esc(&t!("buildsheet-grain")), esc(&grain));
    if let Some(row) = row
        && row.count > sheet.count
    {
        let _ = writeln!(
            html,
            "<tr><td>{}</td><td>{}</td></tr>",
            esc(&t!("buildsheet-cut-list")),
            esc(&t!("buildsheet-row-count", "label" => row.label.as_str(), "count" => row.count))
        );
    }
    html.push_str("</table>\n");

    // A solid-wood glue-up: its boards come first, and are drawn on the views.
    let glue = material.filter(|m| m.kind == crate::MaterialKind::SolidWood).and_then(|m| {
        let part = Part { count: 1, length, width, thickness, glue_up: def.part.glue_up, ..Part::default() };
        let n = crate::cutplan::glue_up(&part, &m.standard)?;
        let (l, w) = crate::cutplan::glue_up_board(&part, n);
        let boards = t!("buildsheet-boards", "count" => n, "thickness" => format_length(thickness), "width" => format_length(w), "length" => format_length(l));
        // Reinforced seams: what goes in each.
        let seams = def
            .part
            .edge_joint
            .seam(thickness, length)
            .map(|(piece, per_seam)| t!("buildsheet-per-seam", "count" => per_seam, "piece" => piece, "seams" => n - 1));
        Some((n, boards, seams))
    });
    // Where each cut is: dimensioned on the views and listed, from the reference face and edge.
    let model = &def.container.model;
    let placed: Vec<(String, (DVec3, DVec3))> =
        cuts(scene, sheet.definition).into_iter().filter_map(|cut| Some((cut.what, cut_box(model, sheet.scale, &cut.ops)?))).collect();
    let profiles = scene
        .profiles
        .iter()
        .filter(|p| p.part == sheet.definition)
        .map(|p| (format!("{} {}", format_length(p.size), p.profile.said_lower()), profile_edges(model, &p.edges)))
        .collect();
    let marks = Marks {
        face: def.part.reference_face,
        edge: def.part.reference_edge,
        end: def.part.reference_end,
        cuts: placed.iter().map(|(_, b)| *b).collect(),
        profiles,
    };
    html.push_str(&views(model, sheet.scale, axes, [length, width, thickness], glue.as_ref().map(|(n, _, _)| (*n as usize, label)), &marks));
    if !placed.is_empty() {
        let from = match (marks.face, marks.edge, marks.end) {
            (Some(_), Some(_), Some(_)) => t!("buildsheet-from-marks-all"),
            (Some(_), Some(_), None) => t!("buildsheet-from-marks"),
            _ => t!("buildsheet-from-drawn"),
        };
        let _ = writeln!(html, "<b>{}</b> <span class=\"meta\">{}</span>", esc(&t!("buildsheet-where-the-cuts-are")), esc(&from));
        if cut_rows(&marks.cuts, axes[0], length).len() > MAX_ROWS {
            // Too many to dimension on the views: a table, by the numbers on the face view.
            let _ = writeln!(
                html,
                "<table class=\"cuts\"><tr><th>#</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
                esc(&t!("buildsheet-column-cut")),
                esc(&t!("buildsheet-column-along")),
                esc(&t!("buildsheet-column-across")),
                esc(&t!("buildsheet-column-into"))
            );
            for (n, (what, b)) in placed.iter().enumerate() {
                let place = where_is(*b, axes, [length, width, thickness], &def.part);
                let cells: String = place.split("; ").map(|c| format!("<td>{}</td>", esc(c))).collect();
                let _ = writeln!(html, "<tr><td>{}</td><td>{}</td>{cells}</tr>", n + 1, esc(what));
            }
            html.push_str("</table>\n");
        } else {
            html.push_str("<ol>");
            for (what, b) in &placed {
                let _ = writeln!(html, "<li>{}: {}.</li>", esc(what), esc(&where_is(*b, axes, [length, width, thickness], &def.part)));
            }
            html.push_str("</ol>\n");
        }
    }

    let _ = writeln!(html, "<b>{}</b><ol>", esc(&t!("buildsheet-steps")));
    for step in steps(scene, sheet.definition, &stock, &size, glue.as_ref().map(|(_, b, s)| (b.as_str(), s.as_deref()))) {
        let _ = writeln!(html, "<li>{}</li>", esc(&step));
    }
    html.push_str("</ol></section>\n");
}

/// What to do to the part, in shop order.
fn steps(scene: &Scene, def: DefinitionId, stock: &str, size: &str, glue: Option<(&str, Option<&str>)>) -> Vec<String> {
    let mut steps = match glue {
        Some((boards, seams)) => vec![
            t!("buildsheet-mill-boards", "boards" => boards, "stock" => stock),
            seams.map_or_else(String::new, |s| t!("buildsheet-cut-for-seams", "what" => s)),
            t!("buildsheet-glue-up", "size" => size),
        ],
        None => vec![t!("buildsheet-mill-to", "size" => size, "stock" => stock)],
    };
    steps.retain(|s| !s.is_empty());
    let mut said: Vec<(String, usize, bool)> = Vec::new(); // the step, how many, at a part's end
    for cut in cuts(scene, def) {
        match said.iter_mut().find(|(s, _, _)| *s == cut.step) {
            Some((_, count, _)) => *count += 1,
            None => said.push((cut.step, 1, cut.at_end)),
        }
    }
    for (step, count, at_end) in said {
        steps.push(match count {
            1 => step,
            // A tenon or tails at each end.
            2 if at_end => format!("{step} {}", t!("buildsheet-at-both-ends")),
            n => format!("{step} {}", t!("buildsheet-in-n-places", "count" => n)),
        });
    }
    for profile in scene.profiles.iter().filter(|p| p.part == def) {
        steps.push(t!("buildsheet-rout", "profile" => profile.describe()));
    }
    steps.push(t!("buildsheet-sand"));
    steps
}

/// Where a cut is on the part, as a box in the views' coordinates (the part's own axes, scaled,
/// from its corner): everything its pushes and pulls reach.
fn cut_box(model: &Model, scale: DVec3, ops: &[crate::joinery::JointOp]) -> Option<(DVec3, DVec3)> {
    let lo = model.bounds()?.0;
    let points = ops.iter().flat_map(|op| op.points.iter().flat_map(move |p| [*p, *p + op.normal * op.distance]));
    let points: Vec<DVec3> = points.map(|p| (p - lo) * scale).collect();
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
}

/// Where one joint's cut lands on one part, in the words the part's own sheet uses: measured from
/// its reference face, edge and end, in its own axes, with `scale` the stretch of the copy that
/// stands there. `None` where the joint kept no cuts on this part (one made before they were
/// kept, or a part simply made to size for the other's recess).
///
/// The staged assembly sequence calls this so that the sizes it gives a step are the ones drawn on
/// the part sheets, rather than a second reckoning of the same cut that could drift from them.
pub(crate) fn cut_place(scene: &Scene, part: DefinitionId, scale: DVec3, ops: &[crate::joinery::JointOp]) -> Option<String> {
    let def = scene.definition(part)?;
    let extents = crate::part::extents(def, DMat3::from_diagonal(scale))?;
    let axes = crate::part::axes(extents, &def.part);
    let placed = cut_box(&def.container.model, scale, ops)?;
    Some(where_is(placed, axes, axes.map(|i| extents[i]), &def.part))
}

/// Which end, edge and face of a part everything about it is measured from: its reference marks
/// where they are picked and lie along that axis, otherwise the near side of it (the left end,
/// bottom edge and bottom face as the views draw them). `true` is the axis's far side.
///
/// `where_is` reads it, and so does `other_hand`, so what the page says and what it says about the
/// design sharing it are worked out from one rule rather than two that could drift.
fn measured_from(part: &crate::part::PartInfo, [l, w, t]: [usize; 3]) -> [bool; 3] {
    let far = |side: Option<crate::part::Side>, axis: usize| side.filter(|s| s.axis.index() == axis).is_some_and(|s| s.positive);
    [far(part.reference_end, l), far(part.reference_edge, w), far(part.reference_face, t)]
}

/// What a sheet drawn as one design has to say about the others sharing it: which of the three
/// readings run the other way for them, so a step about one can't read as if it disagreed with the
/// page. `None` where they are all read the same way, which is what matching reference marks on
/// each of them gets you.
///
/// Every design is measured from its own marks and the page is drawn as one of them, so a reading
/// reverses only where the two disagree once the turn between them is taken into account.
fn other_hand(scene: &Scene, sheet: &Sheet) -> Option<String> {
    let drawn = scene.definition(sheet.definition)?;
    let here = measured_from(&drawn.part, crate::part::axes(crate::part::extents(drawn, DMat3::from_diagonal(sheet.scale))?, &drawn.part));
    let (mut mirrored, mut reversed) = (false, [false; 3]);
    for other in &sheet.others {
        let Some(def) = scene.definition(other.definition) else { continue };
        let Some(extents) = crate::part::extents(def, DMat3::from_diagonal(other.scale)) else { continue };
        let there = measured_from(&def.part, crate::part::axes(extents, &def.part));
        mirrored |= other.flips.count_ones() % 2 == 1;
        for (i, reversed) in reversed.iter_mut().enumerate() {
            *reversed |= here[i] != (there[i] ^ (other.flips & (1 << i) != 0));
        }
    }
    // A key is a literal in `t!` or the i18n guard can't see it, so the three readings are a
    // match rather than an array of keys.
    let reading = |i: usize| match i {
        0 => t!("buildsheet-reading-length"),
        1 => t!("buildsheet-reading-width"),
        _ => t!("buildsheet-reading-depth"),
    };
    let said: Vec<String> = reversed.iter().enumerate().filter(|(_, r)| **r).map(|(i, _)| reading(i)).collect();
    let list = match &said[..] {
        [] => return None,
        [one] => one.clone(),
        [a, b] => t!("buildsheet-two-readings", "first" => a.as_str(), "second" => b.as_str()),
        [a, b, c] => t!("buildsheet-three-readings", "first" => a.as_str(), "second" => b.as_str(), "third" => c.as_str()),
        _ => unreachable!("three readings"),
    };
    let one = sheet.others.len() == 1;
    let other = match (one, mirrored) {
        (true, true) => t!("buildsheet-other-is-mirrored"),
        (true, false) => t!("buildsheet-other-is-turned"),
        (false, true) => t!("buildsheet-others-are-mirrored"),
        (false, false) => t!("buildsheet-others-are-turned"),
    };
    let step = if one { t!("buildsheet-a-step-about-it") } else { t!("buildsheet-a-step-about-one") };
    Some(t!("buildsheet-drawn-as-one", "other" => other, "step" => step, "readings" => list))
}

/// Where a cut is, said from the reference face and edge (or, before they're picked, the bottom
/// face and edge as the views draw them) and the left end as drawn. The part's own sheet and the
/// assembly step that cuts it both say it from here, so the two can't disagree.
fn where_is((lo, hi): (DVec3, DVec3), [l, w, t]: [usize; 3], [length, width, thickness]: [f64; 3], part: &crate::part::PartInfo) -> String {
    const CLOSE: f64 = 1.0 / 64.0;
    let near = |a: f64, b: f64| (a - b).abs() < CLOSE;
    let (face, edge) = (part.reference_face, part.reference_edge);
    let [end_far, edge_far, face_far] = measured_from(part, [l, w, t]);
    let mut said = Vec::new();
    // Along the length, from the reference end (or the left end as drawn).
    let marked = part.reference_end.filter(|s| s.axis.index() == l).is_some();
    let (end_name, other_end) = if marked {
        (t!("buildsheet-the-reference-end"), t!("buildsheet-the-other-end"))
    } else {
        (t!("buildsheet-the-left-end"), t!("buildsheet-the-right-end"))
    };
    let (from, to) = if end_far { (length - hi[l], length - lo[l]) } else { (lo[l], hi[l]) };
    if near(from, 0.0) && near(to, length) {
        said.push(t!("buildsheet-the-full-length"));
    } else if near(from, 0.0) {
        said.push(t!("buildsheet-at-end", "end" => end_name, "long" => format_length(to - from)));
    } else if near(to, length) {
        said.push(t!("buildsheet-at-end", "end" => other_end, "long" => format_length(to - from)));
    } else {
        said.push(t!("buildsheet-from-end", "at" => format_length(from), "end" => end_name, "long" => format_length(to - from)));
    }
    // Across the width, from the reference edge.
    let edge_name = if edge.filter(|s| s.axis.index() == w).is_some() { t!("buildsheet-the-reference-edge") } else { t!("buildsheet-the-bottom-edge") };
    let (from, to) = if edge_far { (width - hi[w], width - lo[w]) } else { (lo[w], hi[w]) };
    if near(from, 0.0) && near(to, width) {
        said.push(t!("buildsheet-across-the-full-width"));
    } else if near(from, 0.0) {
        said.push(t!("buildsheet-in-from-edge", "in" => format_length(to), "edge" => edge_name));
    } else if near(to, width) {
        said.push(t!("buildsheet-in-from-edge", "in" => format_length(to - from), "edge" => t!("buildsheet-the-other-edge")));
    } else {
        said.push(t!("buildsheet-from-edge", "at" => format_length(from), "edge" => edge_name, "wide" => format_length(to - from)));
    }
    // Into the thickness, from the reference face.
    let face_name = if face.filter(|s| s.axis.index() == t).is_some() { t!("buildsheet-the-reference-face") } else { t!("buildsheet-the-bottom-face") };
    let (from, to) = if face_far { (thickness - hi[t], thickness - lo[t]) } else { (lo[t], hi[t]) };
    if near(from, 0.0) && near(to, thickness) {
        said.push(t!("buildsheet-through"));
    } else if near(from, 0.0) {
        said.push(t!("buildsheet-deep-from-face", "deep" => format_length(to), "face" => face_name));
    } else if near(to, thickness) {
        said.push(t!("buildsheet-deep-from-face", "deep" => format_length(to - from), "face" => t!("buildsheet-the-other-face")));
    } else {
        said.push(t!("buildsheet-from-to-face", "from" => format_length(from), "to" => format_length(to), "face" => face_name));
    }
    said.join("; ")
}

/// What's measured from on a part's views: its reference face and edge, and its cuts' boxes.
struct Marks {
    face: Option<crate::part::Side>,
    edge: Option<crate::part::Side>,
    end: Option<crate::part::Side>,
    cuts: Vec<(DVec3, DVec3)>,
    /// Edge profiles: what each is, and the box edges it runs along (the part's own coordinates).
    profiles: Vec<(String, Vec<[DVec3; 2]>)>,
}

/// The box edges a profile runs along, in the part's own coordinates (see [`crate::profile::Edges`]).
fn profile_edges(model: &Model, edges: &crate::profile::Edges) -> Vec<[DVec3; 2]> {
    let Some((lo, hi)) = model.bounds() else { return Vec::new() };
    let corner = |coords: [(usize, f64); 3]| {
        let mut p = DVec3::ZERO;
        for (axis, v) in coords {
            p[axis] = v;
        }
        p
    };
    match *edges {
        crate::profile::Edges::AroundFace { axis, positive, sides } => {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let z = if positive { hi[axis] } else { lo[axis] };
            // `[u-, u+, v-, v+]`: the edges along v at each end of u, then along u at each end of v.
            let along_v = |at: f64| [corner([(axis, z), (u, at), (v, lo[v])]), corner([(axis, z), (u, at), (v, hi[v])])];
            let along_u = |at: f64| [corner([(axis, z), (v, at), (u, lo[u])]), corner([(axis, z), (v, at), (u, hi[u])])];
            let all = [along_v(lo[u]), along_v(hi[u]), along_u(lo[v]), along_u(hi[v])];
            all.into_iter().zip(sides).filter(|(_, on)| *on).map(|(e, _)| e).collect()
        }
        crate::profile::Edges::Along { axis, corners } => {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let at = [(lo[u], lo[v]), (hi[u], lo[v]), (hi[u], hi[v]), (lo[u], hi[v])];
            at.into_iter()
                .zip(corners)
                .filter(|(_, on)| *on)
                .map(|((cu, cv), _)| [corner([(u, cu), (v, cv), (axis, lo[axis])]), corner([(u, cu), (v, cv), (axis, hi[axis])])])
                .collect()
        }
    }
}

/// One cut (or addition, like a tenon) a joint made on a part's design.
struct Cut {
    /// Its step: `Cut the mortise for Side apron (...).`
    step: String,
    /// What it is, short: `Mortise and tenon, Side apron`.
    what: String,
    /// Its pushes and pulls on the part's geometry (none for joints made before they were kept).
    ops: Vec<crate::joinery::JointOp>,
    /// A tenon or tails: at the part's end.
    at_end: bool,
}

/// The cuts joints made on a part's design, one each.
fn cuts(scene: &Scene, def: DefinitionId) -> Vec<Cut> {
    let name = |d: DefinitionId| scene.definition(d).map_or_else(|| t!("buildsheet-another-part"), |d| d.name.clone());
    // Joints are kept per pair of parts placed, so a design made as copies (four legs from one
    // component, turned to each corner) has one for every copy's meeting. Each cut on this
    // design is one, whichever parts it takes (a leg's mortise holds the front apron on one
    // corner and a side apron on the next).
    let mut cuts: Vec<(Vec<crate::joinery::JointOp>, Vec<&crate::joinery::Joint>)> = Vec::new();
    for joint in scene.joints.iter().filter(|j| j.cut == def || j.into == def) {
        let here: Vec<crate::joinery::JointOp> = joint.ops.iter().filter(|op| op.part == def).cloned().collect();
        // Joints without their cuts kept (or none on this part): one per kind, part and size.
        let same = |(ops, joints): &&mut (Vec<crate::joinery::JointOp>, Vec<&crate::joinery::Joint>)| {
            if here.is_empty() {
                ops.is_empty() && joints.iter().any(|j| j.kind == joint.kind && j.cut == joint.cut && j.into == joint.into && j.detail == joint.detail)
            } else {
                *ops == here
            }
        };
        match cuts.iter_mut().find(|c| same(c)) {
            Some((_, joints)) => joints.push(joint),
            None => cuts.push((here, vec![joint])),
        }
    }
    let mut out = Vec::new();
    for (ops, joints) in cuts {
        let joint = joints[0];
        // Which parts it takes, and on how many of the copies (one leg's mortise holds a front
        // apron on two legs and a side apron on the other two).
        let mut others: Vec<(String, usize)> = Vec::new();
        for j in joints.iter().filter(|j| j.kind == joint.kind && (j.into == def) == (joint.into == def) && j.detail == joint.detail) {
            let other = name(if j.cut == def { j.into } else { j.cut });
            match others.iter_mut().find(|(o, _)| *o == other) {
                Some((_, n)) => *n += 1,
                None => others.push((other, 1)),
            }
        }
        let other = others.iter().map(|(o, _)| o.clone()).collect::<Vec<_>>().join(&t!("buildsheet-or"));
        // The list of where the cuts are says which copies take which.
        let counted = match others.as_slice() {
            [(one, _)] => one.clone(),
            many => many.iter().map(|(o, n)| t!("buildsheet-on-n", "other" => o.as_str(), "count" => *n)).collect::<Vec<_>>().join(", "),
        };
        let kind = joint.kind.said_lower();
        // A part let into another (a shelf in a dado) has no cut of its own: its size includes it,
        // so the step says that rather than a cut to make, and there is nothing to mark out.
        let fits_in = joint.into != def && joint.kind.lets_in();
        let say = |key: &str| {
            woodsketch_i18n::text_with(
                key,
                &[
                    ("other", woodsketch_i18n::Arg::from(other.as_str())),
                    ("sizes", woodsketch_i18n::Arg::from(joint.detail.as_str())),
                    ("kind", woodsketch_i18n::Arg::from(kind.as_str())),
                ],
            )
        };
        let step = match (joint.kind, joint.into == def) {
            (JointKind::MortiseAndTenon, true) => say("buildsheet-cut-mortise"),
            (JointKind::MortiseAndTenon, false) => say("buildsheet-cut-tenon"),
            (JointKind::Dowels, _) => say("buildsheet-drill-dowels"),
            (JointKind::Biscuits, _) => say("buildsheet-cut-biscuits"),
            (JointKind::Dovetails, true) => say("buildsheet-cut-pins"),
            (JointKind::Dovetails, false) => say("buildsheet-cut-tails"),
            (JointKind::Splines, _) => say("buildsheet-cut-spline"),
            (JointKind::LooseTenons, _) => say("buildsheet-cut-loose-tenons"),
            (JointKind::PocketScrews, false) => say("buildsheet-drill-pockets"),
            (JointKind::PocketScrews, true) => say("buildsheet-pocket-screwed-to-it"),
            (JointKind::BoxJoint | JointKind::HalfLap, _) => say("buildsheet-cut-with"),
            (_, true) => say("buildsheet-cut-for"),
            (_, false) => say("buildsheet-fits-into"),
        };
        let what = t!("buildsheet-what-cut", "kind" => joint.kind.said(), "counted" => counted);
        let ops = if fits_in { Vec::new() } else { ops };
        out.push(Cut { step, what, ops, at_end: joint.cut == def && matches!(joint.kind, JointKind::MortiseAndTenon | JointKind::Dovetails) });
    }
    out
}

/// The three views, to scale: the face (length across, width up), the edge below it (length
/// across, thickness up) and the end beside that (width across, thickness up), each with its
/// overall dimensions; a glue-up's boards (`(how many, the part's letter)`) are drawn on them. The
/// reference face and edge are marked and the cuts numbered, measured from the edge.
fn views(model: &Model, scale: DVec3, [l, w, t]: [usize; 3], [length, width, thickness]: [f64; 3], boards: Option<(usize, &str)>, marks: &Marks) -> String {
    const ROOM: f64 = 640.0;
    const GAP: f64 = 60.0; // between views, and room for dimensions
    const ROW: f64 = 16.0; // between rows of a cut's dimensions
    let lo = model.bounds().map_or(DVec3::ZERO, |b| b.0);
    // Points in the part's own scaled axes, from its corner.
    let at = |p: DVec3| (p - lo) * scale;
    let s = (ROOM / (length + width)).min(260.0 / (width + thickness)).min(40.0);
    let segments = drawn_edges(model);

    let face_h = width * s;
    let edge_h = thickness * s;
    let near = |a: f64, b: f64| (a - b).abs() < 1.0 / 64.0;
    // Above the face view, a row of dimensions for each place a cut is along it; too many to read
    // (crowded), they're left to the table under the views, and the cuts only numbered.
    let mut rows = cut_rows(&marks.cuts, l, length);
    let crowded = rows.len() > MAX_ROWS;
    if crowded {
        rows.clear();
    }
    let (x0, y_face) = (GAP, GAP + ROW * rows.len() as f64);
    let y_edge = y_face + face_h + GAP;
    let x_end = x0 + length * s + GAP;
    let total_w = x_end + width * s + GAP;
    let total_h = y_edge + edge_h + GAP * 0.8;

    let triangles: Vec<[DVec3; 3]> = model.faces().flat_map(|(_, f)| model.triangulate(f)).map(|t| t.map(at)).collect();

    let mut svg = format!(r#"<svg width="{total_w:.0}" height="{total_h:.0}" viewBox="0 0 {total_w:.1} {total_h:.1}" xmlns="http://www.w3.org/2000/svg">"#);
    // Each view: which axes go across and up, which one it looks along and from which side, and
    // where its corner is (SVG y grows down). Edges behind the part's faces are dashed.
    let view = |svg: &mut String, across: usize, up: usize, (depth, toward): (usize, f64), ox: f64, oy: f64, height: f64| {
        let flat = |p: DVec3| DVec2::new(ox + p[across] * s, oy + height - p[up] * s);
        let mut hidden_lines = String::new();
        let mut seen_lines = String::new();
        for [a, b] in &segments {
            let (pa, pb) = (at(*a), at(*b));
            let (fa, fb) = (flat(pa), flat(pb));
            if fa.distance(fb) < 0.3 {
                continue;
            }
            for (from, to, hidden) in runs(pa, pb, fa.distance(fb), |p| behind(&triangles, p, across, up, depth, toward)) {
                let (fa, fb) = (flat(pa.lerp(pb, from)), flat(pa.lerp(pb, to)));
                let out = if hidden { &mut hidden_lines } else { &mut seen_lines };
                let _ = write!(out, r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#, fa.x, fa.y, fb.x, fb.y);
            }
        }
        // Hidden first, so a seen edge in front of a hidden one is drawn over it.
        let _ = write!(svg, r##"<g class="hidden" stroke="#888" stroke-width="0.8" stroke-dasharray="4 3">{hidden_lines}</g>"##);
        let _ = write!(svg, r##"<g stroke="#222" stroke-width="1">{seen_lines}</g>"##);
    };
    // Third-angle: the face from above, the edge below it from the front, the end from the right.
    view(&mut svg, l, w, (t, 1.0), x0, y_face, face_h);
    view(&mut svg, l, t, (w, -1.0), x0, y_edge, edge_h);
    view(&mut svg, w, t, (l, 1.0), x_end, y_edge, edge_h);
    // A glue-up: the boards it's made from, as the cutting diagrams name them (B-1, B-2...), their
    // seams along the face and across the end, and in the end, each board's growth rings
    // alternating (up, then down).
    if let Some((n, label)) = boards.filter(|(n, _)| *n > 1) {
        let strip = width / n as f64;
        let mut glue = String::new();
        for k in 1..n {
            let y = y_face + face_h - k as f64 * strip * s;
            let x = x_end + k as f64 * strip * s;
            let _ = write!(
                glue,
                r#"<line x1="{x0:.2}" y1="{y:.2}" x2="{:.2}" y2="{y:.2}"/><line x1="{x:.2}" y1="{y_edge:.2}" x2="{x:.2}" y2="{:.2}"/>"#,
                x0 + length * s,
                y_edge + edge_h
            );
        }
        let _ = write!(svg, r##"<g class="glue-up" stroke="#b0703a" stroke-width="1">{glue}</g>"##);
        for k in 0..n {
            let y = y_face + face_h - (k as f64 + 0.5) * strip * s;
            let _ = write!(
                svg,
                r##"<text x="{:.1}" y="{:.1}" text-anchor="middle" fill="#b0703a">{}-{}</text>"##,
                x0 + length * s / 2.0,
                y + 4.0,
                esc(label),
                k + 1
            );
            // Growth rings: an arc across the board's end, bowed up or down in turn.
            let (left, right) = (x_end + k as f64 * strip * s, x_end + (k + 1) as f64 * strip * s);
            let middle = y_edge + edge_h / 2.0;
            let bow = if k % 2 == 0 { -edge_h * 0.35 } else { edge_h * 0.35 };
            let _ = write!(
                svg,
                r##"<path class="rings" d="M{:.2},{:.2} Q{:.2},{:.2} {:.2},{:.2}" fill="none" stroke="#b0703a" stroke-width="0.8"/>"##,
                left + strip * s * 0.15,
                middle - bow / 2.0,
                (left + right) / 2.0,
                middle + bow,
                right - strip * s * 0.15,
                middle - bow / 2.0
            );
        }
    }
    // The reference edge (on the face view) and face (on the edge view), in blue, and each cut
    // numbered as in the list below the views, with how far it is from the reference edge.
    let blue = "#2a5ac8";
    let edge_far = marks.edge.filter(|e| e.axis.index() == w).is_some_and(|e| e.positive);
    let face_far = marks.face.filter(|f| f.axis.index() == t).is_some_and(|f| f.positive);
    let edge_y = if edge_far { y_face } else { y_face + face_h };
    let face_y = if face_far { y_edge } else { y_edge + edge_h };
    if marks.edge.is_some() {
        let _ = write!(
            svg,
            r##"<line class="reference" x1="{x0:.1}" y1="{edge_y:.1}" x2="{:.1}" y2="{edge_y:.1}" stroke="{blue}" stroke-width="3"/>"##,
            x0 + length * s
        );
        let _ = write!(svg, r##"<text x="{:.1}" y="{:.1}" fill="{blue}">ref. edge</text>"##, x0 + length * s + 4.0, edge_y + 4.0);
    }
    if marks.face.is_some() {
        let _ = write!(
            svg,
            r##"<line class="reference" x1="{x0:.1}" y1="{face_y:.1}" x2="{:.1}" y2="{face_y:.1}" stroke="{blue}" stroke-width="3"/>"##,
            x0 + length * s
        );
        let _ = write!(svg, r##"<text x="{:.1}" y="{:.1}" fill="{blue}">ref. face</text>"##, x0 + length * s + 4.0, face_y + 4.0);
    }
    let mut across_used: Vec<f64> = Vec::new();
    for (n, (lo, hi)) in marks.cuts.iter().enumerate() {
        let (cx, cy) = (x0 + (lo[l] + hi[l]) / 2.0 * s, y_face + face_h - (lo[w] + hi[w]) / 2.0 * s);
        let _ = write!(
            svg,
            r##"<g class="cut-number"><circle cx="{cx:.1}" cy="{cy:.1}" r="7" fill="white" stroke="{blue}"/><text x="{cx:.1}" y="{:.1}" text-anchor="middle" fill="{blue}">{}</text></g>"##,
            cy + 4.0,
            n + 1
        );
        // From the reference edge (or the bottom edge) to the cut's near side, just left of it.
        let near = if edge_far { y_face + face_h - hi[w] * s } else { y_face + face_h - lo[w] * s };
        if !crowded && (near - edge_y).abs() > 2.0 {
            // Stepped aside from another cut's at the same place.
            let mut x = (x0 + lo[l] * s - 8.0).max(x0 + 4.0);
            while across_used.iter().any(|u: &f64| (u - x).abs() < 1.0) {
                x -= 26.0;
            }
            across_used.push(x);
            dimension(&mut svg, DVec2::new(x, edge_y), DVec2::new(x, near), &format_length((near - edge_y).abs() / s));
        }
    }
    // The woodworker's marks: the face mark's loop on the face view, its tail to the reference
    // edge; the edge mark's caret on the edge view, pointing to the reference face.
    let polyline = |svg: &mut String, points: Vec<DVec2>, class: &str| {
        let d: Vec<String> = points.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect();
        let _ = write!(svg, r##"<polyline class="{class}" points="{}" fill="none" stroke="{blue}" stroke-width="1.5"/>"##, d.join(" "));
    };
    if marks.face.is_some() {
        let tail = if edge_far { width * 0.45 } else { -width * 0.45 };
        let mark = crate::part::face_mark(length.min(width) * 0.12, tail);
        polyline(&mut svg, mark.iter().map(|p| DVec2::new(x0 + (length / 2.0 + p.x) * s, y_face + face_h - (width / 2.0 + p.y) * s)).collect(), "face-mark");
    }
    if marks.edge.is_some() {
        let mark = crate::part::edge_mark(thickness * 0.35, if face_far { 1.0 } else { -1.0 });
        polyline(
            &mut svg,
            mark.iter().map(|p| DVec2::new(x0 + (length / 2.0 + p.x) * s, y_edge + edge_h - (thickness / 2.0 + p.y) * s)).collect(),
            "edge-mark",
        );
    }
    // Edge profiles: their edges in orange, where a view sees them from the front, each named
    // once beside its first edge.
    let orange = "#c8641e";
    let extent = |axis: usize| {
        if axis == l {
            length
        } else if axis == w {
            width
        } else {
            thickness
        }
    };
    let views_on: [(usize, usize, usize, f64, f64, f64, f64); 3] =
        [(l, w, t, 1.0, x0, y_face, face_h), (l, t, w, -1.0, x0, y_edge, edge_h), (w, t, l, 1.0, x_end, y_edge, edge_h)];
    for (label, edges) in &marks.profiles {
        let mut named = false;
        for &(across, up, depth, toward, ox, oy, height) in &views_on {
            let flat = |p: DVec3| DVec2::new(ox + p[across] * s, oy + height - p[up] * s);
            let front = if toward > 0.0 { extent(depth) } else { 0.0 };
            for [a, b] in edges {
                let (pa, pb) = (at(*a), at(*b));
                let (fa, fb) = (flat(pa), flat(pb));
                if fa.distance(fb) < 2.0 || !(near(pa[depth], front) && near(pb[depth], front)) {
                    continue;
                }
                let _ = write!(
                    svg,
                    r##"<line class="profile" x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{orange}" stroke-width="3" opacity="0.8"/>"##,
                    fa.x, fa.y, fb.x, fb.y
                );
                if !named {
                    named = true;
                    let mid = (fa + fb) / 2.0;
                    let _ = write!(svg, r##"<text x="{:.1}" y="{:.1}" fill="{orange}" text-anchor="middle">{}</text>"##, mid.x, mid.y + 14.0, esc(label));
                }
            }
        }
    }
    // The reference end (or the left end as drawn), on the face view.
    let end_far = marks.end.filter(|e| e.axis.index() == l).is_some_and(|e| e.positive);
    let end_x = if end_far { x0 + length * s } else { x0 };
    if marks.end.is_some() {
        let _ = write!(
            svg,
            r##"<line class="reference" x1="{end_x:.1}" y1="{y_face:.1}" x2="{end_x:.1}" y2="{:.1}" stroke="{blue}" stroke-width="3"/>"##,
            y_face + face_h
        );
        let _ = write!(svg, r##"<text x="{end_x:.1}" y="{:.1}" text-anchor="middle" fill="{blue}">ref. end</text>"##, y_face + face_h + 26.0);
    }
    // Each cut's place along the length, a row apiece above the face (numbered as on the face):
    // from the end to its near side, then how long it is; and on the edge view, how deep it goes
    // from the reference face (unless it goes through).
    for (row, cuts) in rows.iter().enumerate() {
        let (lo, hi) = marks.cuts[cuts[0]];
        let y = y_face - 16.0 - ROW * (row + 1) as f64;
        let (from, to) = (x0 + lo[l] * s, x0 + hi[l] * s);
        let close_side = if end_far { to } else { from };
        let _ = write!(
            svg,
            r##"<text x="{:.1}" y="{:.1}" text-anchor="end" fill="{blue}">{}</text>"##,
            x0 - 22.0,
            y + 4.0,
            cuts.iter().map(|n| (n + 1).to_string()).collect::<Vec<_>>().join(", ")
        );
        if (close_side - end_x).abs() > 2.0 {
            dimension(&mut svg, DVec2::new(end_x.min(close_side), y), DVec2::new(end_x.max(close_side), y), &format_length((close_side - end_x).abs() / s));
        }
        dimension(&mut svg, DVec2::new(from, y), DVec2::new(to, y), &format_length(hi[l] - lo[l]));
    }
    // Depths, from the face each cut opens on (a cut through, or inside, like a mortise in an
    // edge, has none here), beside the cut; each depth once per place.
    let mut drawn: Vec<(f64, f64, f64)> = Vec::new();
    for (lo, hi) in marks.cuts.iter().filter(|_| !crowded) {
        let y = |v: f64| y_edge + edge_h - v * s;
        let (open, far) = match (near(lo[t], 0.0), near(hi[t], thickness)) {
            (true, false) => (y(0.0), y(hi[t])),
            (false, true) => (y(thickness), y(lo[t])),
            _ => continue,
        };
        let x = if x0 + lo[l] * s - 8.0 > x0 + 4.0 { x0 + lo[l] * s - 6.0 } else { x0 + hi[l] * s + 6.0 };
        if (far - open).abs() <= 2.0 || drawn.iter().any(|&(dx, a, b)| (dx - x).abs() < 1.0 && (a - open).abs() < 0.5 && (b - far).abs() < 0.5) {
            continue;
        }
        drawn.push((x, open, far));
        dimension(&mut svg, DVec2::new(x, open.max(far)), DVec2::new(x, open.min(far)), &format_length((far - open).abs() / s));
    }
    // Overall dimensions.
    dimension(&mut svg, DVec2::new(x0, y_face - 16.0), DVec2::new(x0 + length * s, y_face - 16.0), &format_length(length));
    dimension(&mut svg, DVec2::new(x0 - 16.0, y_face + face_h), DVec2::new(x0 - 16.0, y_face), &format_length(width));
    dimension(&mut svg, DVec2::new(x0 - 16.0, y_edge + edge_h), DVec2::new(x0 - 16.0, y_edge), &format_length(thickness));
    dimension(&mut svg, DVec2::new(x_end, y_edge + edge_h + 16.0), DVec2::new(x_end + width * s, y_edge + edge_h + 16.0), &format_length(width));
    for (text, x, y) in [("Face", x0, y_face + face_h + 14.0), ("Edge", x0, y_edge + edge_h + 30.0), ("End", x_end, y_edge - 8.0)] {
        let _ = write!(svg, r##"<text x="{x:.1}" y="{y:.1}" fill="#777">{text}</text>"##);
    }
    svg.push_str("</svg>\n");
    svg
}

/// Past this many rows of cut dimensions, the sheet gives a table of where the cuts are instead.
const MAX_ROWS: usize = 4;

/// Each place along the length (`l`) a cut is, with the cuts there (a leg's two mortises at one
/// corner share one), leaving out cuts the full length.
fn cut_rows(cuts: &[(DVec3, DVec3)], l: usize, length: f64) -> Vec<Vec<usize>> {
    let near = |a: f64, b: f64| (a - b).abs() < 1.0 / 64.0;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for (n, (lo, hi)) in cuts.iter().enumerate() {
        if near(lo[l], 0.0) && near(hi[l], length) {
            continue;
        }
        match rows.iter_mut().find(|r| near(cuts[r[0]].0[l], lo[l]) && near(cuts[r[0]].1[l], hi[l])) {
            Some(row) => row.push(n),
            None => rows.push(vec![n]),
        }
    }
    rows
}

/// A segment split where it goes in and out of sight: `(from, to, hidden)` as fractions along it,
/// tested every pixel or so of its `length` on the page.
fn runs(a: DVec3, b: DVec3, length: f64, hidden: impl Fn(DVec3) -> bool) -> Vec<(f64, f64, bool)> {
    let steps = (length / 1.5).ceil().clamp(1.0, 400.0) as usize;
    let mut out: Vec<(f64, f64, bool)> = Vec::new();
    for i in 0..steps {
        let (from, to) = (i as f64 / steps as f64, (i + 1) as f64 / steps as f64);
        let h = hidden(a.lerp(b, (from + to) / 2.0));
        match out.last_mut() {
            Some(last) if last.2 == h => last.1 = to,
            _ => out.push((from, to, h)),
        }
    }
    out
}

/// Whether a face of the part is between `p` and the eye, looking along axis `depth` from its
/// `toward` (+1 or -1) side: a triangle covering `p` across the view (not just at its edge) and
/// nearer the eye.
fn behind(triangles: &[[DVec3; 3]], p: DVec3, across: usize, up: usize, depth: usize, toward: f64) -> bool {
    const EPS: f64 = 1e-4;
    let q = DVec2::new(p[across], p[up]);
    triangles.iter().any(|t| {
        let [a, b, c] = t.map(|v| DVec2::new(v[across], v[up]));
        let area = (b - a).perp_dot(c - a);
        if area.abs() < 1e-12 {
            return false;
        }
        // Barycentric weights, all inside (margins scaled to the triangle's size).
        let (wa, wb) = ((b - q).perp_dot(c - q) / area, (c - q).perp_dot(a - q) / area);
        let wc = 1.0 - wa - wb;
        let margin = 1e-4;
        if wa <= margin || wb <= margin || wc <= margin {
            return false;
        }
        let d = wa * t[0][depth] + wb * t[1][depth] + wc * t[2][depth];
        (d - p[depth]) * toward > EPS
    })
}

/// A dimension line from `a` to `b` with end ticks and its text.
fn dimension(svg: &mut String, a: DVec2, b: DVec2, text: &str) {
    let dir = (b - a).normalize_or_zero();
    let tick = DVec2::new(-dir.y, dir.x) * 4.0;
    let _ = write!(svg, r##"<g stroke="#888" stroke-width="0.8"><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"##, a.x, a.y, b.x, b.y);
    for p in [a, b] {
        let _ = write!(svg, r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#, p.x - tick.x, p.y - tick.y, p.x + tick.x, p.y + tick.y);
    }
    svg.push_str("</g>");
    let mid = (a + b) / 2.0;
    if dir.x.abs() >= dir.y.abs() {
        let _ = write!(svg, r#"<text x="{:.1}" y="{:.1}" text-anchor="middle">{}</text>"#, mid.x, mid.y - 4.0, esc(text));
    } else if a.distance(b) < 32.0 {
        // Too short to write along: level, beside it.
        let _ = write!(svg, r#"<text x="{:.1}" y="{:.1}" text-anchor="end">{}</text>"#, mid.x - 6.0, mid.y + 4.0, esc(text));
    } else {
        let _ = write!(
            svg,
            r#"<text x="{:.1}" y="{:.1}" text-anchor="middle" transform="rotate(-90 {:.1} {:.1})">{}</text>"#,
            mid.x - 5.0,
            mid.y,
            mid.x - 5.0,
            mid.y,
            esc(text)
        );
    }
}

/// The model's edges worth drawing: not the soft ones inside a curve (faces meeting under 30°,
/// or softened in SketchUp) or hidden ones.
fn drawn_edges(model: &Model) -> Vec<[DVec3; 2]> {
    let soft = 30f64.to_radians().cos();
    model
        .edges()
        .filter(|(_, e)| !e.hidden)
        .filter(|(id, _)| {
            let faces = model.edge_faces(*id);
            match faces[..] {
                [a, b] => match (model.face(a), model.face(b)) {
                    (Some(fa), Some(fb)) => fa.normal.dot(fb.normal) < soft,
                    _ => true,
                },
                _ => true,
            }
        })
        .map(|(_, e)| model.edge_points(e))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::library::LIBRARY;
    use crate::{Document, InstanceId};

    fn board(doc: &mut Document, origin: DVec3, length_dir: DVec3, width_dir: DVec3, [l, w, t]: [f64; 3]) -> InstanceId {
        let oak = doc.add_preset(LIBRARY.iter().find(|p| p.name == "Red Oak").unwrap());
        doc.add_board(&Board { origin, length_dir, width_dir, length: l, width: w, thickness: t }, Some(oak)).unwrap()
    }

    #[test]
    fn a_sheet_per_part_with_size_views_and_steps_in_order() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.rename_instance(side, "Side");
        doc.rename_instance(shelf, "Shelf");
        doc.let_in(shelf, side, 0.25).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Bookcase");
        assert_eq!(html.matches("<section class=\"sheet\">").count(), 2, "one sheet per part");
        assert!(html.contains("Side") && html.contains("Shelf"));
        assert!(html.contains("30\" x 11 1/4\" x 3/4\""), "the side's finished size");
        assert!(html.contains("20 1/4\" x 11 1/4\" x 3/4\""), "the shelf includes its let-in");
        let dashed = "stroke-dasharray=\"4 3\"><line";
        assert!(html.contains(dashed), "the dado's far edges, out of sight in a view, are dashed");
        let plain = {
            let mut doc = Document::default();
            board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
            to_html(doc.scene(), &crate::cutlist::cut_list(doc.scene()), "Plain")
        };
        assert!(!plain.contains(dashed), "a plain board hides nothing");
        assert!(html.contains("Cut the dado for Shelf (1/4\" deep)."), "the side's step");
        assert!(html.contains("Fits into the dado in Side"), "the shelf's note");
        assert_eq!(html.matches("<svg").count(), 5, "drawings for each part, the exploded assembly, and one for each of its 2 steps");
        assert_eq!(html.matches("class=\"step-picture\"").count(), 2);
        assert!(html.contains("Assemble: The whole piece") && html.contains("Glue"), "how it goes together");
        let mill = html.find("Mill to").unwrap();
        let dado = html.find("Cut the dado").unwrap();
        let sand = html.rfind("Sand.").unwrap();
        assert!(mill < dado && dado < sand, "shop order");
    }

    #[test]
    fn a_step_carries_its_joint_and_sends_you_to_the_sheets_it_is_cut_on() {
        use crate::part::{PartAxis, Side};
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.rename_instance(side, "Side");
        doc.rename_instance(shelf, "Shelf");
        doc.let_in(shelf, side, 0.25).unwrap();
        doc.edit_part(side, |p| {
            p.reference_face = Some(Side { axis: PartAxis::Z, positive: false });
            p.reference_edge = Some(Side { axis: PartAxis::Y, positive: false });
        });
        let html = to_html(doc.scene(), &crate::cutlist::cut_list(doc.scene()), "Case");
        // The step that makes the dado says where it is, measured from the side's reference face.
        let steps = &html[html.find("Assemble:").expect("the assembly")..];
        assert_eq!(steps.matches("<table class=\"joints\">").count(), 1, "one step makes the joint: {steps}");
        assert!(steps.contains("<th colspan=\"3\">Dado <span class=\"meta\">(1/4\" deep)</span></th>"), "{steps}");
        assert!(
            steps.contains("<td>Side: dado</td><td>12\" from the left end, 3/4\" long; across the full width; 1/4\" deep from the reference face</td>"),
            "{steps}"
        );
        assert!(steps.contains("<td>Shelf: made to size for the dado</td><td></td>"), "nothing to mark out on the shelf: {steps}");
        // Each letter links to the sheet the same cut is drawn on.
        assert!(steps.contains(r##"<a href="#sheet-A">A</a>"##) && steps.contains(r##"<a href="#sheet-B">B</a>"##), "{steps}");
        assert!(html.contains(r#"<span class="label" id="sheet-A">A</span>"#), "the letter badge is the anchor");
        assert_eq!(html.matches(" id=\"sheet-").count(), 2, "one anchor per letter");
    }

    #[test]
    fn parts_that_arent_wood_get_no_sheet() {
        let mut doc = Document::default();
        let shelf = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        let glass = board(&mut doc, DVec3::new(0.0, 20.0, 0.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.25]);
        let other = doc.add_material(crate::MaterialKind::Other);
        doc.paint(&[crate::Entity::Instance(glass)], Some(other));
        let _ = shelf;
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Cabinet");
        assert_eq!(html.matches("<section class=\"sheet\">").count(), 1, "only the shelf");
    }

    #[test]
    fn copies_make_one_sheet_with_a_count_and_profiles_are_steps() {
        let mut doc = Document::default();
        let leg = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::X, [28.0, 1.5, 1.5]);
        doc.profile_edges(leg, crate::profile::Profile::Chamfer, 0.125, crate::profile::Edges::Along { axis: 0, corners: [true; 4] }).unwrap();
        doc.selection_mut().extend([crate::Entity::Instance(leg)]);
        doc.group_selection(crate::DefinitionKind::Component);
        let copies: Vec<glam::DAffine3> = (1..4).map(|i| glam::DAffine3::from_translation(DVec3::X * 10.0 * f64::from(i))).collect();
        doc.transform_entities(&[crate::Entity::Instance(leg)], &copies, true).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Table");
        assert_eq!(html.matches("<section class=\"sheet\">").count(), 1);
        assert!(html.contains("Make 4, all the same"));
        assert!(html.contains("Rout the edges: 1/8\" Chamfer, 4 edges."));
        // The chamfered edges drawn on the views, and named.
        assert!(html.contains("class=\"profile\"") && html.contains(">1/8\" chamfer<"), "{html}");
    }

    #[test]
    fn a_wide_top_says_to_glue_it_up_first() {
        let mut doc = Document::default();
        board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [36.0, 20.0, 0.75]);
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Table");
        assert!(html.contains("Mill 3 boards 3/4\" x ~ 6 15/16\" x 37\" from Red Oak"), "{html}");
        let glue = html.find("Glue them edge to edge").unwrap();
        assert!(glue < html.find("Sand.").unwrap());
        // The boards drawn: two seams on the face and the end, each board named as in the diagrams.
        assert_eq!(html.matches("class=\"rings\"").count(), 3);
        assert!(html.contains(">A-1<") && html.contains(">A-3<") && html.contains("class=\"glue-up\""), "{html}");
    }

    #[test]
    fn cuts_are_placed_from_the_reference_face_and_edge() {
        use crate::part::{PartAxis, Side};
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
        doc.rename_instance(shelf, "Shelf");
        doc.let_in(shelf, side, 0.25).unwrap();
        let html = |doc: &Document| to_html(doc.scene(), &crate::cutlist::cut_list(doc.scene()), "Case");
        let before = html(&doc);
        assert!(
            before.contains("Where the cuts are") && before.contains("pick the reference face and edge in Entity Info"),
            "measured from the drawing until picked"
        );
        doc.edit_part(side, |p| {
            p.reference_face = Some(Side { axis: PartAxis::Z, positive: false });
            p.reference_edge = Some(Side { axis: PartAxis::Y, positive: false });
        });
        let after = html(&doc);
        assert!(after.contains("Dado, Shelf: 12\" from the left end, 3/4\" long; across the full width; 1/4\" deep from the reference face."), "{after}");
        assert_eq!(after.matches("class=\"reference\"").count(), 2, "the face and edge marked");
        assert!(after.contains("class=\"face-mark\"") && after.contains("class=\"edge-mark\""), "the woodworker's marks");
        assert!(after.contains("class=\"cut-number\""));
        // The dado's place along the side and its depth, dimensioned on the views.
        let svg = &after[after.find("Side</h2>").unwrap_or(0)..];
        let svg = &svg[..svg.find("</svg>").unwrap()];
        assert!(svg.contains(">12\"<") && svg.contains(">3/4\"<") && svg.contains(">1/4\"<"), "12\" to the dado, 3/4\" wide, 1/4\" deep: {svg}");
        // Measured from the other end once it's the reference end.
        doc.edit_part(side, |p| p.reference_end = Some(Side { axis: PartAxis::X, positive: true }));
        let from_end = html(&doc);
        assert!(from_end.contains("Dado, Shelf: 17 1/4\" from the reference end, 3/4\" long"), "{from_end}");
        assert_eq!(from_end.matches("class=\"reference\"").count(), 3, "face, edge and end marked");
        // The shelf, let in, has no cut of its own to place.
        let shelf_sheet = &after[after.find("Shelf</h2>").unwrap()..];
        assert!(!shelf_sheet[..shelf_sheet.find("</section>").unwrap()].contains("Where the cuts are"));
    }

    #[test]
    fn parts_alike_but_drawn_a_little_differently_share_a_sheet() {
        let mut doc = Document::default();
        let a = board(&mut doc, DVec3::ZERO, DVec3::X, DVec3::Y, [20.0, 5.0, 0.75]);
        let b = board(&mut doc, DVec3::new(0.0, 10.0, 0.0), DVec3::X, DVec3::Y, [20.0, 5.0, 0.75]);
        doc.rename_instance(a, "Slat");
        doc.rename_instance(b, "Slat");
        // A seam drawn across one's top: its top is two faces now, same shape.
        doc.enter(b);
        doc.edit(|m| m.add_line(DVec3::new(8.0, 0.0, 0.75), DVec3::new(8.0, 5.0, 0.75)));
        assert_eq!(doc.model().faces().count(), 7, "the seam split its top");
        doc.exit();
        let html = to_html(doc.scene(), &crate::cutlist::cut_list(doc.scene()), "Rack");
        assert_eq!(html.matches("Slat</h2>").count(), 1, "one sheet: {html}");
        assert!(html.contains("Make 2, all the same"));
    }

    #[test]
    fn many_cuts_go_in_a_table_instead_of_crowding_the_views() {
        let mut doc = Document::default();
        let side = board(&mut doc, DVec3::ZERO, DVec3::Z, DVec3::Y, [60.0, 11.25, 0.75]);
        // Six shelves let into one side: six places along it.
        for k in 0..6 {
            let shelf = board(&mut doc, DVec3::new(0.0, 0.0, 4.0 + 9.0 * f64::from(k)), DVec3::X, DVec3::Y, [20.0, 11.25, 0.75]);
            doc.rename_instance(shelf, "Shelf");
            doc.let_in(shelf, side, 0.25).unwrap();
        }
        doc.rename_instance(side, "Side");
        let html = to_html(doc.scene(), &crate::cutlist::cut_list(doc.scene()), "Shelves");
        let sheet = &html[html.find("Side</h2>").unwrap()..];
        let sheet = &sheet[..sheet.find("</section>").unwrap()];
        assert!(sheet.contains("<table class=\"cuts\">"), "{sheet}");
        let table = &sheet[sheet.find("<table class=\"cuts\">").unwrap()..];
        assert_eq!(table[..table.find("</table>").unwrap()].matches("<tr><td>").count(), 6, "a row per dado");
        assert!(sheet.contains("<td>4\" from the left end, 3/4\" long</td>"), "{sheet}");
        let svg = &sheet[..sheet.find("</svg>").unwrap()];
        assert!(!svg.contains(">4\"<"), "not dimensioned on the views");
        assert_eq!(svg.matches("class=\"cut-number\"").count(), 6, "but numbered");
    }

    #[test]
    fn a_left_and_a_right_side_are_one_sheet_a_mirrored_pair() {
        let mut doc = Document::default();
        // Two sides (each its own board), a shelf dadoed into both and a back rabbeted into both.
        let left = board(&mut doc, DVec3::new(0.75, 0.0, 0.0), DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let right = board(&mut doc, DVec3::new(21.5, 0.0, 0.0), DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.75, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 10.75, 0.75]);
        let back = board(&mut doc, DVec3::new(0.75, 11.25, 0.0), DVec3::X, DVec3::Z, [20.0, 30.0, 0.5]);
        for (part, name) in [(left, "Side"), (right, "Side"), (shelf, "Shelf"), (back, "Back")] {
            doc.rename_instance(part, name);
        }
        for side in [left, right] {
            doc.let_in(shelf, side, 0.25).unwrap();
            doc.let_in(back, side, 0.25).unwrap();
        }
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Case");
        assert_eq!(html.matches("Side</h2>").count(), 1, "one sheet for both sides");
        assert!(html.contains("Make 2, a mirrored pair (a left and a right)"), "{html}");
        let side = &html[html.find("Side</h2>").unwrap()..];
        let side = &side[..side.find("</section>").unwrap()];
        assert!(side.matches("for Shelf").count() == 1 && side.matches("for Back").count() == 1, "each side's steps once: {side}");
    }

    /// A case whose two sides are their own designs: each takes a dado for the one shelf, so the
    /// two are the same part (mirror images of each other) and share a sheet.
    fn case_with_two_sides() -> (Document, InstanceId, InstanceId) {
        let mut doc = Document::default();
        let left = board(&mut doc, DVec3::new(0.75, 0.0, 0.0), DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let right = board(&mut doc, DVec3::new(21.5, 0.0, 0.0), DVec3::Z, DVec3::Y, [30.0, 11.25, 0.75]);
        let shelf = board(&mut doc, DVec3::new(0.75, 0.0, 12.0), DVec3::X, DVec3::Y, [20.0, 10.75, 0.75]);
        for (part, name) in [(left, "Side"), (right, "Side"), (shelf, "Shelf")] {
            doc.rename_instance(part, name);
        }
        for side in [left, right] {
            doc.let_in(shelf, side, 0.25).unwrap();
        }
        (doc, left, right)
    }

    /// The sheet both sides share, and where each one's own dado is in the words its own page or
    /// step would use.
    fn shared_sheet(scene: &Scene) -> (Sheet, String, String) {
        let list = crate::cutlist::cut_list(scene);
        let (_, sheet, _) =
            sheets(scene, &list).into_iter().find(|(_, s, _)| scene.definition(s.definition).is_some_and(|d| d.name == "Side")).expect("a sheet for the sides");
        assert_eq!(sheet.others.len(), 1, "both sides are on it");
        let place = |def: DefinitionId, scale: DVec3| {
            let cut = cuts(scene, def).into_iter().next().expect("the dado");
            cut_place(scene, def, scale, &cut.ops).expect("where the dado is")
        };
        let (drawn, other) = (place(sheet.definition, sheet.scale), place(sheet.others[0].definition, sheet.others[0].scale));
        (sheet, drawn, other)
    }

    #[test]
    fn a_sheet_drawn_as_one_hand_says_what_reverses_for_the_other() {
        let (doc, ..) = case_with_two_sides();
        let scene = doc.scene();
        let (_, drawn, other) = shared_sheet(scene);
        // The sides are mirror images, so the one dado really is measured into the thickness from
        // opposite faces. Both readings are right about the part in hand; the page draws one.
        let both = [drawn.as_str(), other.as_str()];
        assert!(both.iter().any(|p| p.ends_with("1/4\" deep from the bottom face")), "{both:?}");
        assert!(both.iter().any(|p| p.ends_with("1/4\" deep from the other face")), "{both:?}");
        let html = to_html(scene, &crate::cutlist::cut_list(scene), "Case");
        assert!(html.contains("Drawn as one of them. The other is a mirror image of it, so a step about it measures its depth from the other face."), "{html}");
    }

    #[test]
    fn a_part_drawn_turned_round_is_said_to_be_turned_round_not_a_mirror_image() {
        let mut doc = Document::default();
        // Two rails, each dadoed 4" along and 1" in from its back edge for a divider: the same
        // part, both the same way up. The second is drawn turned a half turn flat on the bench,
        // which is end for end and edge for edge -- two flips, where a pair of cabinet sides is
        // one. Nothing about it is the other hand; it is only written down the other way round.
        for (rail, z) in [(0, 0.0), (1, 10.0)] {
            let along = if rail == 0 { (DVec3::new(0.0, 0.0, z), DVec3::X, DVec3::Y) } else { (DVec3::new(20.0, 4.0, z), DVec3::NEG_X, DVec3::NEG_Y) };
            let rail = board(&mut doc, along.0, along.1, along.2, [20.0, 4.0, 0.75]);
            let divider = board(&mut doc, DVec3::new(4.75, 0.0, z + 0.75), DVec3::Z, DVec3::Y, [3.25, 3.0, 0.75]);
            doc.rename_instance(rail, "Rail");
            doc.rename_instance(divider, "Divider");
            doc.let_in(divider, rail, 0.25).unwrap();
        }
        let scene = doc.scene();
        let list = crate::cutlist::cut_list(scene);
        let (_, sheet, _) =
            sheets(scene, &list).into_iter().find(|(_, s, _)| scene.definition(s.definition).is_some_and(|d| d.name == "Rail")).expect("a sheet for the rails");
        assert_eq!(sheet.others.len(), 1, "one sheet for both rails");
        assert_eq!(sheet.others[0].flips.count_ones(), 2, "end for end and edge for edge: the same part turned");
        // The one dado, read from each rail's own corner: 4" along one and 15 1/4" along the other.
        let place =
            |def: DefinitionId, scale: DVec3| cut_place(scene, def, scale, &cuts(scene, def).into_iter().next().expect("the dado").ops).expect("where it is");
        assert_eq!(place(sheet.definition, sheet.scale), "4\" from the left end, 3/4\" long; 3\" in from the bottom edge; 1/4\" deep from the other face");
        assert_eq!(
            place(sheet.others[0].definition, sheet.others[0].scale),
            "15 1/4\" from the left end, 3/4\" long; 3\" in from the other edge; 1/4\" deep from the other face"
        );
        let html = to_html(scene, &list, "Rack");
        assert!(html.contains("Make 2, all the same"), "{html}");
        assert!(
            html.contains(
                "Drawn as one of them. The other is drawn turned round, so a step about it measures its length from the other end and its width from the other edge."
            ),
            "{html}"
        );
    }

    #[test]
    fn reference_faces_picked_on_both_hands_leave_nothing_to_warn_about() {
        let (mut doc, left, right) = case_with_two_sides();
        // The outside of each side: opposite faces of the two, which is what makes them a pair.
        doc.edit_part(left, |p| p.reference_face = Some(crate::part::Side { axis: crate::part::PartAxis::Z, positive: false }));
        doc.edit_part(right, |p| p.reference_face = Some(crate::part::Side { axis: crate::part::PartAxis::Z, positive: true }));
        let scene = doc.scene();
        let (_, drawn, other) = shared_sheet(scene);
        assert_eq!(drawn, other, "measured from its own reference face, each side's dado reads the same");
        let html = to_html(scene, &crate::cutlist::cut_list(scene), "Case");
        assert!(!html.contains("Drawn as one of them"), "nothing reverses, so nothing to say: {html}");
    }

    #[test]
    fn copies_of_one_leg_turned_to_each_corner_list_each_cut_once() {
        let mut doc = Document::default();
        let cherry = doc.add_preset(LIBRARY.iter().find(|p| p.name == "Cherry").unwrap());
        doc.add_template(&crate::template::Template::Table(crate::template::Table::default()), Some(cherry)).unwrap();
        let list = crate::cutlist::cut_list(doc.scene());
        let html = to_html(doc.scene(), &list, "Table");
        let leg = &html[html.find("Leg</h2>").unwrap()..];
        let leg = &leg[..leg.find("</section>").unwrap()];
        assert_eq!(leg.matches("Cut the mortise").count(), 1, "one step for the leg's two mortises, not eight: {leg}");
        assert!(leg.contains("In 2 places."), "{leg}");
        assert!(leg.contains("Side apron on ") && leg.contains("Front and back apron on "), "which legs take which: {leg}");
        assert!(html.contains("Cut the tenon that goes into Leg") && html.contains("At both ends."));
    }
}
