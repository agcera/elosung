#import "common.typ": *

#let wide = data.columns.len() > 6
#let dense = data.columns.len() > 10
#set document(title: data.title, author: data.company)
#set page(
  paper: "a4",
  flipped: wide,
  margin: (x: 15mm, top: 16mm, bottom: 20mm),
  footer: context [
    #set text(size: 8pt, fill: muted)
    #data.company · #data.generated #h(1fr) #counter(page).display("1 / 1", both: true)
  ],
)
#set text(font: base-font, size: 9pt, fill: ink, number-type: "lining")

#grid(
  columns: (1fr, auto),
  align: (left + bottom, right + bottom),
  wordmark(data.company),
  text(size: 13pt, weight: "bold", fill: ink, upper(data.title)),
)
#v(-4pt)
#line(length: 100%, stroke: 1.2pt + brand)
#v(4pt)
#text(size: 8.5pt, fill: muted, data.filters.join("   ·   "))
#v(8pt)

#if data.rows.len() == 0 [
  #text(fill: muted, data.empty)
] else [
  #set text(size: if dense { 6.5pt } else { 9pt })
  #table(
    columns: data.columns.map(c => if c.numeric { auto } else { 1fr }),
    stroke: (x, y) => if y == 0 { (bottom: 0.8pt + brand) } else if y == data.rows.len() + 1 { (top: 0.8pt + brand) } else { (bottom: 0.4pt + rule) },
    inset: (x: if dense { 2.5pt } else { 5pt }, y: 5pt),
    align: (x, y) => if data.columns.at(x).numeric { right } else { left },
    table.header(..data.columns.map(c => text(size: if dense { 5.8pt } else { 8pt }, weight: "bold", fill: muted, upper(c.label)))),
    ..data.rows.flatten(),
    ..data.totals.enumerate().map(((i, v)) => text(weight: "bold", if i == 0 and v == "" { data.total_label } else { v })),
  )
]
