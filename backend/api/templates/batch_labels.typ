#import "common.typ": *

// A4 sheet, 3 columns × 8 rows of 70 × 37 mm labels (common office label stock).
#set document(title: "Batch labels", author: data.company)
#set page(paper: "a4", margin: (x: 0mm, top: 0.5mm, bottom: 0mm))
#set text(font: base-font, size: 8pt, fill: ink, number-type: "lining")

#let label(l) = box(width: 70mm, height: 37mm, inset: (x: 4mm, y: 3mm), clip: true)[
  #grid(
    columns: (1fr, auto),
    text(size: 7pt, weight: "bold", fill: brand, data.company),
    text(size: 7pt, fill: muted, l.received),
  )
  #v(1mm)
  #text(size: 9pt, weight: "bold", l.name) \
  #text(size: 7.5pt, fill: muted, l.sku)
  #v(1fr)
  #image(bytes(l.barcode), format: "svg", width: 100%, height: 9mm, fit: "stretch")
  #v(0.6mm)
  #align(center, text(font: "DejaVu Sans Mono", size: 7.5pt, l.batch_no))
]

#grid(
  columns: (70mm,) * 3,
  rows: 37mm,
  ..data.labels.map(label),
)
