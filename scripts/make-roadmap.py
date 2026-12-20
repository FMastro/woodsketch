#!/usr/bin/env python3
"""Render docs/BACKLOG.md as the public roadmap served at woodsketch.net/roadmap.

The backlog is the plan (docs/BACKLOG.md, see CLAUDE.md): categories in the order they are
recommended, items in the order to do them, each with an effort in modified Fibonacci points.
It is written for whoever is building WoodSketch, and it was already public -- the repository is
-- but 520 lines of Markdown reads as somebody's notes rather than as a roadmap, and the front
page's hand-written "Where it's headed" list had drifted into claiming the User Guide was still
to come.

So this renders the file instead of anyone keeping a second copy of it: one source, and the page
cannot say something the plan doesn't. It rides the guide's pipeline -- built here, deployed to
GitHub Pages by `.github/workflows/guide.yml`, and served at woodsketch.net/roadmap by a rewrite
in woodsketchweb's `vercel.json` -- for the same reason the guide does: nothing is copied into
the site repository where it could go stale.

    python -I scripts/make-roadmap.py                  # into docs/guide/book/roadmap/index.html
    python -I scripts/make-roadmap.py -o out.html      # somewhere else, to look at it
    python -I scripts/make-roadmap.py --check          # parse it and hold the file to itself

`--check` is the guard, and it runs in CI. It fails when an item would be dropped silently (a
line the parser doesn't recognise as an item is the way this would go wrong), and when the
file's own summary table disagrees with the items under it -- which is how four stale totals
were found, the table having been left behind as items came and went.

The page's colours and fonts are woodsketchweb's (`styles.css`: paper, ink, walnut, oak, maple;
Fraunces over Source Sans 3), so it reads as part of the site rather than as a page from
somewhere else. They are written out here rather than linked, because the page is served from
Pages and must stand up on its own at fmastro.github.io/woodsketch/roadmap/ as well.
"""

import argparse
import datetime
import html
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BACKLOG = ROOT / "docs/BACKLOG.md"
OUT = ROOT / "docs/guide/book/roadmap/index.html"
REPO = "https://github.com/FMastro/woodsketch"
SOURCE = f"{REPO}/blob/main/docs/BACKLOG.md"
# The sections after the numbered categories: answers rather than plans, so they are shown whole
# at the end and are not filtered or sorted with the items.
TAILS = ["Not planned", "Deliberate differences from SketchUp (not planned)", "Testing and infra"]


def rich(text):
    """Markdown's inline bits the backlog actually uses, plus live links for issue numbers."""
    out = html.escape(text)
    out = re.sub(r"`([^`]+)`", r"<code>\1</code>", out)
    out = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", out)
    # `emilk/egui#8450` is an issue somewhere else; a bare `#26` is one of ours.
    out = re.sub(r"\b([\w.-]+/[\w.-]+)#(\d+)\b", r'<a href="https://github.com/\1/issues/\2">\1#\2</a>', out)
    out = re.sub(r"(?<![\w/])#(\d+)\b", rf'<a href="{REPO}/issues/\1">#\1</a>', out)
    return out


def read(path=BACKLOG):
    """The file as categories of items, plus the sections at the end."""
    lines = path.read_text(encoding="utf-8").splitlines()

    table = {}
    for line in lines:
        cells = re.match(r"\|\s*(\d+)\s*\|\s*([^|]+?)\s*\|\s*(\d+)\s*\|\s*([^|]*?)\s*\|", line)
        if cells:
            table[int(cells.group(1))] = {"name": cells.group(2), "points": int(cells.group(3)), "why": cells.group(4)}

    cats, tails, cur, tail, item, done = [], [], None, None, None, []

    def shut():
        nonlocal item
        if cur is not None and item is not None:
            cur["items"].append({"points": item["points"], "html": rich(" ".join(item["text"].split()))})
        item = None

    def shut_done():
        nonlocal done
        if cur is not None and done:
            cur["done"] = rich(" ".join(" ".join(done).split()))
        done = []

    for line in lines:
        head = re.match(r"^## (?:(\d+)\.\s*)?(.+)$", line)
        if head:
            shut(), shut_done()
            number, name = (int(head.group(1)) if head.group(1) else None), head.group(2).strip()
            cur = tail = None
            if name.startswith("Summary"):
                continue
            if name in TAILS:
                tail = {"name": name, "bullets": []}
                tails.append(tail)
                continue
            if number is None:
                continue
            cur = {"n": number, "name": name, "why": table.get(number, {}).get("why", ""), "table": table.get(number, {}).get("points"), "done": "", "items": []}
            cats.append(cur)
            continue

        if tail is not None:
            bullet = re.match(r"^-\s+(.*)$", line)
            if bullet:
                tail["bullets"].append(bullet.group(1))
            elif line.startswith(("  ", "\t")) and tail["bullets"]:
                tail["bullets"][-1] += " " + line.strip()
            continue

        if cur is None:
            continue
        start = re.match(r"^(\d+)\.\s*\[(\d+)\]\s*(.*)$", line)
        if start:
            shut(), shut_done()
            item = {"points": int(start.group(2)), "text": start.group(3)}
            continue
        if item is not None and line.startswith(("   ", "\t")):
            item["text"] += " " + line.strip()
            continue
        shut()
        if line.startswith("Done:") or (done and line.strip()):
            done.append(line.strip().removeprefix("Done:").strip())
            continue
        shut_done()
    shut(), shut_done()

    for cat in cats:
        cat["sum"] = sum(i["points"] for i in cat["items"])
    for section in tails:
        section["bullets"] = [rich(" ".join(b.split())) for b in section["bullets"]]
    return cats, tails, table


def check(cats, tails, table):
    """Hold the file to itself. Returns the complaints, so `--check` can print them all."""
    wrong = []
    written = sum(1 for line in BACKLOG.read_text(encoding="utf-8").splitlines() if re.match(r"^\d+\.\s*\[\d+\]", line))
    parsed = sum(len(c["items"]) for c in cats)
    if written != parsed:
        wrong.append(f"{written} items are written in the file but {parsed} were read: an item's line isn't in the shape the parser knows (`N. [points] text`).")
    for number, row in sorted(table.items()):
        cat = next((c for c in cats if c["n"] == number), None)
        if cat is None:
            wrong.append(f"the summary table has {number}. {row['name']}, which has no section of its own.")
        elif row["points"] != cat["sum"]:
            wrong.append(f"{number}. {cat['name']}: the summary table says {row['points']} points, its items add up to {cat['sum']}.")
    for cat in cats:
        if cat["n"] not in table:
            wrong.append(f"{cat['n']}. {cat['name']} is a section with no line in the summary table.")
        for item in cat["items"]:
            if not item["html"].strip():
                wrong.append(f"{cat['n']}. {cat['name']} has an item with no text.")
    # The grand total, which nothing checked until it had quietly drifted nine points out: the
    # per-category rows were held to their items, and the row adding those rows up was not.
    whole = re.search(r"\| \*\*All\*\* \| \*\*(\d+)\*\* \|", BACKLOG.read_text(encoding="utf-8"))
    if whole is None:
        wrong.append("the summary table has no **All** row adding the categories up.")
    else:
        rows = sum(row["points"] for row in table.values())
        if int(whole.group(1)) != rows:
            wrong.append(f"the summary table's All row says {whole.group(1)} points, its own categories add up to {rows}.")
    for name in TAILS:
        if not any(t["name"] == name for t in tails):
            wrong.append(f'the "{name}" section is gone; if it was renamed, rename it in TAILS too.')
    return wrong


MARK = """<svg class="mark" viewBox="0 0 64 64" aria-hidden="true">
<rect width="64" height="64" rx="14" fill="#7a4a26"/>
<path d="M10 30 L34 18 L54 28 L30 40 Z" fill="#e9c58f"/>
<path d="M10 30 L30 40 L30 48 L10 38 Z" fill="#c8915a"/>
<path d="M30 40 L54 28 L54 36 L30 48 Z" fill="#a8703f"/>
<path d="M17 29.5 C24 27 30 28 36 25 S46 24 49 27.5" fill="none" stroke="#b9824c" stroke-width="1.6" stroke-linecap="round"/>
<path d="M15 32.5 C22 30.5 30 32 38 28.5 S45 29 47 30.5" fill="none" stroke="#b9824c" stroke-width="1.2" stroke-linecap="round" opacity=".8"/>
</svg>"""

STYLE = """
/* woodsketchweb's own tokens (styles.css) and fonts, written out so the page also stands up
   when it is served straight from GitHub Pages, where /styles.css isn't there. Effort is a
   single-hue sequential ramp of the site's oak, light (a tweak) to dark (a project). */
:root {
  --paper: #faf5ec; --card: #fffdf8; --ink: #2b2118; --ink-soft: #5c4a3a;
  --walnut: #5a3519; --oak: #7a4a26; --maple: #e9c58f; --line: #e0d2bc; --faint: #8a7664;
  --track: #ece0ce;
  --e1: #f4e6cd; --e1t: #5a4327; --e2: #e8cb9c; --e2t: #4d3920; --e3: #d8a761; --e3t: #3f2d17;
  --e4: #a8703f; --e4t: #fffdf8; --e5: #7a4a26; --e5t: #fffdf8; --e6: #4a2b13; --e6t: #f4e6cd;
  --serif: Fraunces, Georgia, "Times New Roman", serif;
  --sans: "Source Sans 3", system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
  --mono: ui-monospace, "Cascadia Mono", Consolas, "Liberation Mono", monospace;
  color-scheme: light;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--paper); color: var(--ink); font-family: var(--sans); font-size: 17px; line-height: 1.55; -webkit-text-size-adjust: 100%; }
.wrap { max-width: 1060px; margin: 0 auto; padding-left: max(18px, env(safe-area-inset-left, 0px)); padding-right: max(18px, env(safe-area-inset-right, 0px)); }
a { color: var(--oak); text-underline-offset: 2px; }
a:hover { color: var(--walnut); }
code { font-family: var(--mono); font-size: .88em; background: #f1e7d6; padding: .05em .3em; border-radius: 3px; }
h1, h2, h3 { font-family: var(--serif); color: var(--walnut); line-height: 1.15; margin: 0 0 .4em; font-weight: 700; }
:focus-visible { outline: 2px solid var(--oak); outline-offset: 2px; border-radius: 3px; }

.site-header { background: var(--card); border-bottom: 1px solid var(--line); padding-block: 12px; }
.header-inner { display: flex; align-items: center; gap: 14px; flex-wrap: wrap; }
.brand { display: flex; align-items: center; gap: 10px; text-decoration: none; color: var(--walnut); font-family: var(--serif); font-weight: 700; font-size: 1.25rem; }
.mark { width: 30px; height: 30px; }
.header-inner nav { margin-left: auto; display: flex; gap: 1.1rem; font-size: .95rem; }

main { padding-block: 2.5rem 4rem; }
h1 { font-size: clamp(2rem, 5vw, 2.7rem); margin-bottom: .3em; }
.lede { font-size: 1.08rem; color: var(--ink-soft); max-width: 66ch; margin: 0 0 1rem; }
.lede b { font-family: var(--mono); font-weight: 600; color: var(--ink); font-size: .95em; }
.totals { display: flex; flex-wrap: wrap; gap: .5rem 2.4rem; margin-top: 1.6rem; padding-top: 1.2rem; border-top: 1px solid var(--line); }
.total { display: flex; flex-direction: column; }
.total b { font-family: var(--serif); font-weight: 700; font-size: 1.7rem; color: var(--walnut); font-variant-numeric: tabular-nums; line-height: 1.1; }
.total span { font-size: .72rem; letter-spacing: .09em; text-transform: uppercase; color: var(--faint); }

h2.eyebrow { font-family: var(--sans); font-weight: 700; font-size: .74rem; letter-spacing: .13em; text-transform: uppercase; color: var(--faint); margin: 2.8rem 0 .7rem; }
.overview { border: 1px solid var(--line); border-radius: 10px; background: var(--card); overflow: hidden; }
.orow { display: grid; grid-template-columns: 1.6rem minmax(0, 11rem) minmax(0, 1fr) 3.3rem 4.6rem; align-items: center; gap: .75rem;
  width: 100%; text-align: left; background: none; border: 0; border-top: 1px solid var(--line); padding: .5rem .85rem; font: inherit; color: inherit; cursor: pointer; }
.orow:first-child { border-top: 0; }
.orow:hover { background: #f6eedf; }
.orow[aria-pressed="true"] { background: #f6eedf; box-shadow: inset 3px 0 0 var(--oak); }
.orow .n, .orow .cnt, .orow .pts { font-family: var(--mono); font-variant-numeric: tabular-nums; }
.orow .n { font-size: .8rem; color: var(--faint); text-align: right; }
.orow .nm { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.bar { height: 8px; background: var(--track); border-radius: 4px; overflow: hidden; }
.bar i { display: block; height: 100%; background: var(--oak); border-radius: 0 4px 4px 0; }
.orow .pts { font-size: .85rem; font-weight: 600; text-align: right; }
.orow .cnt { font-size: .76rem; color: var(--ink-soft); text-align: right; }
.flag { color: var(--oak); font-weight: 700; cursor: help; }

.key { display: flex; flex-wrap: wrap; gap: .4rem .85rem; margin: .8rem 0 0; font-size: .8rem; color: var(--ink-soft); align-items: center; }
.key span { letter-spacing: .07em; text-transform: uppercase; font-size: .71rem; color: var(--faint); }
.key b { font-family: var(--mono); font-weight: 600; padding: .1rem .42rem; border-radius: 4px; }

.controls { position: sticky; top: 0; z-index: 9; background: var(--paper); padding-block: .75rem; border-bottom: 1px solid var(--line); margin-top: 2.5rem; }
.bar1 { display: flex; flex-wrap: wrap; gap: .55rem; align-items: center; }
input[type="search"], select { font: inherit; font-size: .92rem; padding: .4rem .6rem; border: 1px solid var(--line); border-radius: 7px; background: var(--card); color: var(--ink); }
input[type="search"] { flex: 1 1 13rem; min-width: 0; }
.chips { display: flex; flex-wrap: wrap; gap: .3rem; }
.chip { font: inherit; font-size: .82rem; padding: .25rem .62rem; border: 1px solid var(--line); border-radius: 999px; background: var(--card); color: var(--ink-soft); cursor: pointer; font-family: var(--mono); font-variant-numeric: tabular-nums; }
.chip:hover { color: var(--ink); }
.chip[aria-pressed="true"] { background: var(--walnut); border-color: var(--walnut); color: #fffdf8; }
.count { font-size: .84rem; color: var(--ink-soft); margin-left: auto; font-variant-numeric: tabular-nums; }
.clear { font: inherit; font-size: .84rem; background: none; border: 0; color: var(--ink-soft); cursor: pointer; text-decoration: underline; padding: .25rem 0; }

.cat { margin-top: 2.3rem; }
.cathead { display: flex; flex-wrap: wrap; align-items: baseline; gap: .3rem .7rem; }
.cathead h3 { font-size: 1.35rem; margin: 0; }
.cathead .n { font-family: var(--serif); font-weight: 700; font-size: 1.35rem; color: var(--oak); }
.cathead .meta { font-family: var(--mono); font-size: .76rem; color: var(--faint); font-variant-numeric: tabular-nums; margin-left: auto; }
.why { color: var(--ink-soft); font-size: .92rem; margin: .15rem 0 0; max-width: 72ch; }
details.done { margin-top: .6rem; }
details.done summary { cursor: pointer; color: var(--ink-soft); font-size: .75rem; letter-spacing: .07em; text-transform: uppercase; font-weight: 600; }
details.done p { margin: .5rem 0 0; color: var(--ink-soft); font-size: .9rem; max-width: 80ch; padding-left: .9rem; border-left: 2px solid var(--line); }

ol.items { list-style: none; margin: .9rem 0 0; padding: 0; display: flex; flex-direction: column; gap: 1px; background: var(--line); border: 1px solid var(--line); border-radius: 10px; overflow: hidden; }
ol.items li { display: grid; grid-template-columns: 2.6rem minmax(0, 1fr); gap: .85rem; padding: .7rem .85rem; background: var(--card); }
.pt { font-family: var(--mono); font-weight: 600; font-size: .82rem; font-variant-numeric: tabular-nums; text-align: center; border-radius: 5px; padding: .14rem 0; height: fit-content; }
.t1 { background: var(--e1); color: var(--e1t); } .t2 { background: var(--e2); color: var(--e2t); }
.t3 { background: var(--e3); color: var(--e3t); } .t4 { background: var(--e4); color: var(--e4t); }
.t5 { background: var(--e5); color: var(--e5t); } .t6 { background: var(--e6); color: var(--e6t); }
.itembody { min-width: 0; max-width: 82ch; }
.itembody .tag { display: block; font-family: var(--mono); font-size: .72rem; color: var(--faint); margin-bottom: .15rem; }
.empty { padding: 2.5rem 0; color: var(--ink-soft); }

.answers { margin-top: 3.5rem; }
.answers section { margin-top: 1.8rem; }
.answers h3 { font-size: 1.2rem; }
.answers ul { margin: .6rem 0 0; padding-left: 1.1rem; max-width: 82ch; }
.answers li { margin: .45rem 0; color: var(--ink-soft); }
.answers li strong { color: var(--ink); }

footer { margin-top: 3.5rem; border-top: 1px solid var(--line); padding-block: 1.4rem 3rem; font-size: .88rem; color: var(--ink-soft); }
footer p { margin: .45rem 0; max-width: 80ch; }
@media (max-width: 660px) {
  .orow { grid-template-columns: 1.4rem minmax(0, 1fr) 3rem 4.4rem; }
  .orow .bar { display: none; }
  .cathead .meta, .count { margin-left: 0; }
}
"""

SCRIPT = """
const tier = p => p <= 2 ? 1 : p === 3 ? 2 : p === 5 ? 3 : p === 8 ? 4 : p <= 21 ? 5 : 6;
const band = p => p <= 2 ? "1-2" : p === 3 ? "3" : p === 5 ? "5" : p === 8 ? "8" : "13+";
const state = { q: "", sort: "order", efforts: new Set(), cats: new Set() };
const plural = (n, word) => n + " " + word + (n === 1 ? "" : "s");

for (const c of CATS) for (const it of c.items) {
  it.plain = (it.html.replace(/<[^>]+>/g, "") + " " + c.name).toLowerCase();
  it.cat = c;
}

const widest = Math.max(...CATS.map(c => c.sum));
document.getElementById("overview").innerHTML = CATS.map(c => {
  const off = c.table != null && c.table !== c.sum
    ? ' <span class="flag" title="The plan\\'s summary table says ' + c.table + ' points here; its items add up to ' + c.sum + '.">&bull;</span>' : "";
  const width = c.sum ? Math.max(2, Math.round(c.sum / widest * 100)) : 0;
  return '<button class="orow" data-cat="' + c.n + '" aria-pressed="false" title="' + c.why + '">'
    + '<span class="n">' + c.n + '</span><span class="nm">' + c.name + '</span>'
    + '<span class="bar"><i style="width:' + width + '%"></i></span>'
    + '<span class="pts">' + c.sum + '</span>'
    + '<span class="cnt">' + plural(c.items.length, "item") + off + '</span></button>';
}).join("");

const matches = it => {
  if (state.efforts.size && !state.efforts.has(band(it.points))) return false;
  return !state.q || it.plain.includes(state.q);
};
const itemHtml = (it, withTag) => '<li><span class="pt t' + tier(it.points) + '" title="' + plural(it.points, "point") + '">'
  + it.points + '</span><div class="itembody">'
  + (withTag ? '<span class="tag">' + it.cat.n + ". " + it.cat.name + '</span>' : "") + it.html + '</div></li>';

function draw() {
  const list = document.getElementById("list");
  const chosen = CATS.filter(c => !state.cats.size || state.cats.has(String(c.n)));
  const groups = chosen.map(c => ({ c, items: c.items.filter(matches) })).filter(g => g.items.length);
  const shown = groups.reduce((n, g) => n + g.items.length, 0);
  const weigh = g => g.items.reduce((m, i) => m + i.points, 0);
  const pts = groups.reduce((n, g) => n + weigh(g), 0);

  document.getElementById("count").textContent = shown ? plural(shown, "item") + " \\u00b7 " + plural(pts, "point") : "nothing matches";
  document.getElementById("clear").hidden = !(state.q || state.efforts.size || state.cats.size);

  if (!shown) {
    list.innerHTML = '<p class="empty">No item matches that. Try a shorter search, or clear the filters.</p>';
    return;
  }
  if (state.sort === "big" || state.sort === "small") {
    const flat = groups.flatMap(g => g.items).sort((a, b) =>
      state.sort === "big" ? b.points - a.points || a.cat.n - b.cat.n : a.points - b.points || a.cat.n - b.cat.n);
    list.innerHTML = '<ol class="items">' + flat.map(it => itemHtml(it, true)).join("") + '</ol>';
    return;
  }
  const order = state.sort === "weight" ? [...groups].sort((a, b) => weigh(b) - weigh(a)) : groups;
  list.innerHTML = order.map(g => '<section class="cat"><div class="cathead"><span class="n">' + g.c.n
    + '.</span><h3>' + g.c.name + '</h3><span class="meta">' + g.items.length + " of " + g.c.items.length
    + " &middot; " + weigh(g) + ' pts</span></div>'
    + (g.c.why ? '<p class="why">' + g.c.why + '</p>' : "")
    + (g.c.done ? '<details class="done"><summary>Already done here</summary><p>' + g.c.done + '</p></details>' : "")
    + '<ol class="items">' + g.items.map(it => itemHtml(it, false)).join("") + '</ol></section>').join("");
}

document.getElementById("q").addEventListener("input", e => { state.q = e.target.value.trim().toLowerCase(); draw(); });
document.getElementById("sort").addEventListener("change", e => { state.sort = e.target.value; draw(); });
for (const chip of document.querySelectorAll("[data-effort]")) {
  chip.addEventListener("click", () => {
    const k = chip.dataset.effort;
    if (state.efforts.has(k)) state.efforts.delete(k); else state.efforts.add(k);
    chip.setAttribute("aria-pressed", String(state.efforts.has(k)));
    draw();
  });
}
for (const row of document.querySelectorAll("[data-cat]")) {
  row.addEventListener("click", () => {
    const k = row.dataset.cat;
    if (state.cats.has(k)) state.cats.delete(k); else state.cats.add(k);
    row.setAttribute("aria-pressed", String(state.cats.has(k)));
    draw();
  });
}
document.getElementById("clear").addEventListener("click", () => {
  state.q = ""; state.efforts.clear(); state.cats.clear();
  document.getElementById("q").value = "";
  for (const el of document.querySelectorAll("[data-effort],[data-cat]")) el.setAttribute("aria-pressed", "false");
  draw();
});
draw();
"""


def render(cats, tails):
    items = sum(len(c["items"]) for c in cats)
    points = sum(c["sum"] for c in cats)
    today = datetime.date.today().strftime("%d %B %Y").lstrip("0")
    data = json.dumps([{k: c[k] for k in ("n", "name", "why", "table", "done", "items", "sum")} for c in cats], separators=(",", ":"))

    answers = "".join(
        f'<section><h3>{html.escape(t["name"])}</h3><ul>' + "".join(f"<li>{b}</li>" for b in t["bullets"]) + "</ul></section>"
        for t in tails
    )

    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>WoodSketch roadmap</title>
<meta name="description" content="What is planned for WoodSketch, in the order it is meant to happen, with an effort for every item. Generated from the plan in the repository, so it cannot say something the plan does not.">
<link rel="canonical" href="https://woodsketch.net/roadmap">
<link rel="icon" href="https://woodsketch.net/favicon.svg" type="image/svg+xml">
<meta name="theme-color" content="#7a4a26">
<meta property="og:type" content="website">
<meta property="og:site_name" content="WoodSketch">
<meta property="og:title" content="WoodSketch roadmap">
<meta property="og:description" content="What is planned, in order, with an effort for every item -- generated from the plan in the repository.">
<meta property="og:url" content="https://woodsketch.net/roadmap">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Fraunces:opsz,wght@9..144,500;9..144,700&family=Source+Sans+3:wght@400;600;700&display=swap" rel="stylesheet">
<style>{STYLE}</style>
</head>
<body>
<header class="site-header">
  <div class="wrap header-inner">
    <a class="brand" href="https://woodsketch.net/">{MARK}<span>WoodSketch</span></a>
    <nav aria-label="Site">
      <a href="https://woodsketch.net/">Home</a>
      <a href="https://woodsketch.net/help/">User guide</a>
      <a href="{REPO}">GitHub</a>
    </nav>
  </div>
</header>

<main class="wrap">
  <h1>Roadmap</h1>
  <p class="lede">What is planned for WoodSketch, in the order it is meant to happen. This page is
  generated from <a href="{SOURCE}">the plan in the repository</a>, so it cannot say something the
  plan doesn't, and items disappear from it as they ship.</p>
  <p class="lede"><strong>The numbers are size, not dates.</strong> Effort is in modified Fibonacci
  points: a <b>1</b> is a quick tweak, a <b>3</b> a focused hour or two, an <b>8</b> a feature the
  size of a new joint, a <b>21</b> a milestone like reading SketchUp files, and <b>100</b> a project
  of its own. Nothing here is promised for a particular release, and the order moves when somebody
  asks for something they actually need &mdash; <a href="{REPO}/issues/new/choose">an issue</a> or a
  word in <a href="{REPO}/discussions">Discussions</a> is what moves it.</p>
  <p class="lede">If you would like to build one of these: the small items are the ones to pick up,
  and sorting by fewest points first brings them together. Say so on an issue first, so two people
  don't write the same thing twice.</p>
  <div class="totals">
    <div class="total"><b>{items}</b><span>Open items</span></div>
    <div class="total"><b>{points:,}</b><span>Points</span></div>
    <div class="total"><b>{len(cats)}</b><span>Categories</span></div>
  </div>

  <h2 class="eyebrow">Where the weight is</h2>
  <div class="overview" id="overview"></div>
  <p class="key"><span>Effort</span>
    <b class="t1">1&ndash;2</b><b class="t2">3</b><b class="t3">5</b><b class="t4">8</b><b class="t5">13&ndash;21</b><b class="t6">40+</b>
  </p>

  <div class="controls">
    <div class="bar1">
      <input type="search" id="q" placeholder="Search the roadmap&hellip;" aria-label="Search items" autocomplete="off">
      <select id="sort" aria-label="Sort">
        <option value="order">In order</option>
        <option value="big">Most points first</option>
        <option value="small">Fewest points first</option>
        <option value="weight">Biggest categories first</option>
      </select>
      <div class="chips" role="group" aria-label="Filter by effort">
        <button class="chip" data-effort="1-2" aria-pressed="false">1&ndash;2</button>
        <button class="chip" data-effort="3" aria-pressed="false">3</button>
        <button class="chip" data-effort="5" aria-pressed="false">5</button>
        <button class="chip" data-effort="8" aria-pressed="false">8</button>
        <button class="chip" data-effort="13+" aria-pressed="false">13+</button>
      </div>
      <button class="clear" id="clear" hidden>Clear filters</button>
      <span class="count" id="count"></span>
    </div>
  </div>

  <div id="list"></div>

  <div class="answers">
    <h2 class="eyebrow">Asked and answered</h2>
    {answers}
  </div>
</main>

<footer class="wrap">
  <p>Generated from <a href="{SOURCE}"><code>docs/BACKLOG.md</code></a> on {today}. The file is the
  plan; this is a view of it, rebuilt whenever the plan changes.</p>
  <p>Click a category above to show only its items. Issue numbers link to GitHub. A dot beside a
  category's count means the plan's own summary table and its items disagree about the points.</p>
  <p><a href="https://woodsketch.net/">WoodSketch</a> &middot;
     <a href="https://woodsketch.net/help/">User guide</a> &middot;
     <a href="{REPO}/releases">Release notes</a> &middot;
     <a href="{REPO}/issues/new/choose">Report a problem or suggest an idea</a></p>
</footer>

<script>
const CATS = {data};
{SCRIPT}
</script>
</body>
</html>
"""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="parse the plan and hold it to itself; write nothing")
    parser.add_argument("-o", "--out", type=Path, default=OUT, help=f"where to write it (default {OUT.relative_to(ROOT)})")
    chosen = parser.parse_args()

    if not BACKLOG.exists():
        sys.exit(f"{BACKLOG.relative_to(ROOT)} isn't there")
    cats, tails, table = read()
    items = sum(len(c["items"]) for c in cats)
    points = sum(c["sum"] for c in cats)

    wrong = check(cats, tails, table)
    print(f"{len(cats)} categories, {items} items, {points} points, {len(tails)} sections of answers")
    if wrong:
        sys.exit("the plan disagrees with itself:\n  " + "\n  ".join(wrong))
    if chosen.check:
        return 0

    chosen.out.parent.mkdir(parents=True, exist_ok=True)
    chosen.out.write_text(render(cats, tails), encoding="utf-8")
    print(f"written to {chosen.out} ({chosen.out.stat().st_size // 1024} KB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
