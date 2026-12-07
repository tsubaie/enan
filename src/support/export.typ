// The page a note's PDF is set on (NOTES-B29). `support::export::pdf` hands it the note as inputs;
// the body arrives as markup with every one of the note's own marks escaped.
#let rtl = sys.inputs.rtl
#let ink = luma(40)
#let quiet = luma(110)
#let rule = luma(170)

#set document(title: sys.inputs.title)
#set page(paper: "a4", margin: 2cm, numbering: "1")
#set text(
  font: ("Sakkal Majalla", "IBM Plex Sans Arabic"),
  size: 11pt,
  fill: ink,
  lang: if rtl { "ar" } else { "en" },
  dir: if rtl { direction.rtl } else { direction.ltr },
)
#set par(leading: 0.85em, spacing: 1.2em)
#set table(stroke: 0.5pt + rule, inset: 6pt)
#set list(indent: 0.4em, marker: ([•], [–]))
#set enum(indent: 0.4em)
#show heading: set block(above: 1.4em, below: 0.8em)
#show link: set text(fill: rgb("#1d4ed8"))
// The one font carried here has no fixed-width face.
#show raw: set text(font: ("Sakkal Majalla", "IBM Plex Sans Arabic"), size: 1.15em)
#show raw.where(block: true): it => block(
  width: 100%,
  fill: luma(245),
  inset: 8pt,
  radius: 4pt,
  text(dir: direction.ltr, it),
)
#show quote.where(block: true): it => block(
  inset: (x: 1em, y: 0.2em),
  stroke: if rtl { (right: 2pt + rule) } else { (left: 2pt + rule) },
  text(fill: quiet, it.body),
)

#let divider = line(length: 100%, stroke: 0.5pt + rule)

// A checklist box, drawn: the font has no glyph for one.
#let todo(done) = box(
  width: 0.8em,
  height: 0.8em,
  baseline: 0.1em,
  radius: 1.5pt,
  stroke: 0.6pt + quiet,
  fill: if done { quiet } else { none },
  if done {
    // Placed from the left whatever the page's direction, or the tick lands outside its box.
    place(left + top, line(start: (20%, 52%), end: (42%, 74%), stroke: 0.9pt + white))
    place(left + top, line(start: (42%, 74%), end: (80%, 26%), stroke: 0.9pt + white))
  },
)

#block(below: 1.6em)[
  #text(size: 20pt, weight: "bold", sys.inputs.title)
  #linebreak()
  #text(size: 9.5pt, fill: quiet, sys.inputs.subtitle)
]

#eval(sys.inputs.body, mode: "markup", scope: (todo: todo, divider: divider))
