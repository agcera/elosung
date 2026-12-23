#import "common.typ": *

// Follows the company's printed delivery-note pad.
// Kinyarwanda labels need native-speaker review before release.
#let t = if data.lang == "rw" {
  (
    title: "PROFORMA",
    client-tin: "TIN y'umukiriya",
    tel: "Tel",
    code: "Kode",
    place: "Ahantu",
    date: "Itariki",
    paid: "BYISHYUWE",
    unpaid: "BITARISHYUWE",
    client: "Umukiriya",
    qty: "Ingano",
    items: "IBICURUZWA",
    price: "Igiciro",
    total: "Igiteranyo",
    grand: "IGITERANYO",
    delivered: "Byatanzwe na",
    received: "Byakiriwe na",
    signature: "Umukono",
    valid: "Izarangira ku wa",
    notes: "Icyitonderwa",
    by: "Yateguwe na",
    disclaimer: "Iyi proforma si fagitire. Ibiciro bigenwa n'igihe igurisha rikorewe kandi ibicuruzwa biterwa n'ububiko buhari.",
    cancelled: "YAHAGARITSWE",
  )
} else {
  (
    title: "PROFORMA INVOICE",
    client-tin: "Client Tin",
    tel: "Tel",
    code: "Code",
    place: "Place",
    date: "Date",
    paid: "PAID",
    unpaid: "UNPAID",
    client: "Client",
    qty: "Qty",
    items: "ITEMS",
    price: "U. Price",
    total: "T. Price",
    grand: "TOTAL",
    delivered: "Delivered by",
    received: "Received by",
    signature: "Signature",
    valid: "Valid until",
    notes: "Notes",
    by: "Prepared by",
    disclaimer: "This proforma is not an invoice. Prices are confirmed at the time of sale and items are subject to stock availability.",
    cancelled: "CANCELLED",
  )
}

#set document(title: data.number, author: data.company)
#set page(
  paper: "a4",
  margin: (x: 16mm, top: 12mm, bottom: 16mm),
  footer: context [
    #set text(size: 8pt, fill: muted)
    #data.company #h(1fr) #data.number · #counter(page).display("1 / 1", both: true)
  ],
  background: if data.cancelled {
    rotate(-30deg, text(size: 72pt, weight: "bold", fill: rgb(180, 40, 40, 40), t.cancelled))
  },
)
#set text(font: base-font, size: 11pt, fill: ink, number-type: "lining")
#set par(justify: false)

#let border = 0.8pt + ink
// A printed label followed by its value on a dotted line that runs to the end of the column.
#let field(label, value) = grid(
  columns: (auto, 1fr),
  column-gutter: 3pt,
  align: bottom,
  text(weight: "bold", label + ":"),
  box(width: 100%, inset: (x: 3pt, bottom: 2pt), stroke: (bottom: (paint: ink, thickness: 0.7pt, dash: "dotted")))[#if value == none [#sym.zws] else [#value]],
)
#let tick(label) = grid(
  columns: (auto, 16mm),
  column-gutter: 5pt,
  align: horizon,
  text(weight: "bold", label), rect(width: 16mm, height: 7mm, stroke: border),
)

#grid(
  columns: (1fr, 40mm, 1fr),
  column-gutter: 6mm,
  align: (left + top, center + top, left + top),
  stack(
    spacing: 7pt,
    text(size: 17pt, weight: "bold", upper(data.company.replace(",", ", "))),
    text(weight: "bold", "TIN: " + data.company_tin),
    field(t.client-tin, data.customer.tin),
    field(t.tel, data.customer.phone),
    field(t.code, none),
  ),
  image("logo.png", width: 32mm),
  stack(
    spacing: 9pt,
    v(24pt),
    field(t.place, data.customer.location),
    field(t.date, data.issued),
  ),
)
#v(-4pt)
#grid(
  columns: (1fr, 40mm, 1fr),
  column-gutter: 6mm,
  align: (left, center, right),
  [], tick(t.paid), tick(t.unpaid),
)

#v(2pt)
#align(center, text(size: 17pt, weight: "bold")[#t.title N#super[o]: #text(fill: rgb("#C8321E"), data.number)])
#v(-2pt)
#field(
  t.client,
  if data.customer.company != none { data.customer.company + " (" + data.customer.name + ")" } else { data.customer.name },
)
#v(2pt)

// Empty rows fill the first page as on the pad.
#let blank = calc.max(0, 19 - data.lines.len())
#table(
  columns: (22mm, 1fr, 32mm, 36mm),
  rows: (8mm,) + (auto,) * (data.lines.len() + blank) + (11mm,),
  stroke: border,
  inset: (x: 5pt, y: 6.2pt),
  align: (x, y) => if y == 0 or x == 0 { center + horizon } else if x == 1 { left + horizon } else { right + horizon },
  table.header(..(t.qty, t.items, t.price, t.total).map(h => text(weight: "bold", h))),
  ..data.lines.map(l => ([#l.qty #text(size: 8.5pt, fill: muted, l.unit)], [#l.name], l.unit_price, l.total)).flatten(),
  ..range(blank).map(_ => ([#sym.zws], [], [], [])).flatten(),
  table.cell(colspan: 3, align: right + horizon, text(size: 14pt, weight: "bold", t.grand)),
  text(size: 13pt, weight: "bold", data.total),
)

#block(breakable: false)[
  #v(2pt)
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 20mm,
    row-gutter: 10pt,
    text(weight: "bold", t.delivered + ":"), text(weight: "bold", t.received + ":"),
    text(weight: "bold", t.signature), text(weight: "bold", t.signature),
  )
  #v(12mm)
  #set text(size: 8.5pt, fill: muted)
  #t.valid: #text(fill: ink, weight: "bold", data.valid_until) · #t.by: #data.issuer
  #if data.notes != none [\ #t.notes: #data.notes]
  \ #t.disclaimer
]
