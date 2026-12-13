#import "common.typ": *

// Kinyarwanda labels need native-speaker review before release.
#let t = if data.lang == "rw" {
  (
    title: "PROFORMA",
    number: "Nimero",
    issued: "Yatanzwe ku wa",
    valid: "Izarangira ku wa",
    to: "Umukiriya",
    phone: "Telefone",
    tin: "TIN",
    location: "Aho aherereye",
    no: "No",
    product: "Igicuruzwa",
    unit: "Igipimo",
    qty: "Ingano",
    price: "Igiciro",
    total: "Igiteranyo",
    grand: "Igiteranyo cyose",
    notes: "Icyitonderwa",
    by: "Yateguwe na",
    disclaimer: "Iyi proforma si fagitire. Ibiciro bigenwa n'igihe igurisha rikorewe kandi ibicuruzwa biterwa n'ububiko buhari.",
    cancelled: "YAHAGARITSWE",
  )
} else {
  (
    title: "PROFORMA INVOICE",
    number: "Number",
    issued: "Issued",
    valid: "Valid until",
    to: "Customer",
    phone: "Phone",
    tin: "TIN",
    location: "Location",
    no: "No",
    product: "Product",
    unit: "Unit",
    qty: "Qty",
    price: "Unit price",
    total: "Amount",
    grand: "Total",
    notes: "Notes",
    by: "Prepared by",
    disclaimer: "This proforma is not an invoice. Prices are confirmed at the time of sale and items are subject to stock availability.",
    cancelled: "CANCELLED",
  )
}

#set document(title: data.number, author: data.company)
#set page(
  paper: "a4",
  margin: (x: 18mm, top: 18mm, bottom: 22mm),
  footer: context [
    #set text(size: 8pt, fill: muted)
    #data.company #h(1fr) #data.number · #counter(page).display("1 / 1", both: true)
  ],
  background: if data.cancelled {
    rotate(-30deg, text(size: 72pt, weight: "bold", fill: rgb(180, 40, 40, 40), t.cancelled))
  },
)
#set text(font: base-font, size: 10pt, fill: ink, number-type: "lining")
#set par(justify: false)

#grid(
  columns: (1fr, auto),
  align: (left + bottom, right + bottom),
  wordmark(data.company),
  text(size: 14pt, weight: "bold", tracking: 0.5pt, fill: ink, t.title),
)
#v(-4pt)
#line(length: 100%, stroke: 1.2pt + brand)
#v(10pt)

#grid(
  columns: (1fr, auto),
  column-gutter: 24pt,
  [
    #text(size: 8pt, fill: muted, upper(t.to)) \
    #if data.customer.company != none [#text(weight: "bold", data.customer.company) \ ]
    #data.customer.name \
    #t.phone: #data.customer.phone
    #if data.customer.tin != none [\ #t.tin: #data.customer.tin]
    #if data.customer.location != none [\ #t.location: #data.customer.location]
  ],
  table(
    columns: 2,
    stroke: none,
    inset: (x: 0pt, y: 2.5pt),
    column-gutter: 12pt,
    align: (left, right),
    text(fill: muted, t.number), text(weight: "bold", data.number),
    text(fill: muted, t.issued), data.issued,
    text(fill: muted, t.valid), data.valid_until,
  ),
)

#v(14pt)

#table(
  columns: (auto, 1fr, auto, auto, auto, auto),
  stroke: (x, y) => if y == 0 { (bottom: 0.8pt + brand) } else { (bottom: 0.4pt + rule) },
  inset: (x: 5pt, y: 6pt),
  align: (x, y) => if x >= 3 { right } else { left },
  table.header(
    ..(t.no, t.product, t.unit, t.qty, t.price, t.total).map(h => text(size: 8.5pt, weight: "bold", fill: muted, upper(h))),
  ),
  ..data.lines.map(l => (
    str(l.no),
    [#l.name #linebreak() #text(size: 8pt, fill: muted, l.sku)],
    l.unit,
    l.qty,
    l.unit_price,
    l.total,
  )).flatten(),
)

#v(6pt)
#align(right, block(width: 45%)[
  #line(length: 100%, stroke: 0.8pt + brand)
  #v(-2pt)
  #grid(
    columns: (1fr, auto),
    column-gutter: 12pt,
    align: (left + horizon, right + horizon),
    text(weight: "bold", t.grand + " (" + data.currency + ")"),
    text(weight: "bold", size: 12pt, data.total),
  )
])

#if data.notes != none [
  #v(12pt)
  #text(size: 8pt, fill: muted, upper(t.notes)) \
  #data.notes
]

#v(18pt)
#text(size: 9pt)[#t.by: #data.marketer]
#v(4pt)
#text(size: 8.5pt, fill: muted, t.disclaimer)
