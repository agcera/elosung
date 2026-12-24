#import "common.typ": *

// Kinyarwanda labels need native-speaker review before release.
#let t = if data.lang == "rw" {
  (
    title: "FAGITIRE",
    number: "Nimero",
    issued: "Itariki",
    store: "Iduka",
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
    subtotal: "Igiteranyo mbere y'igabanyirizwa",
    discount: "Igabanyirizwa",
    grand: "Igiteranyo cyose",
    paid: "Byishyuwe",
    balance: "Ibisigaye kwishyurwa",
    debt: "Umwenda usigaye ku wa",
    due: "Itariki yo kwishyura",
    once: "Uzishyurwa inshuro imwe",
    parts: "Uzishyurwa mu byiciro",
    notes: "Icyitonderwa",
    by: "Yagurishijwe na",
    reversed: "YASESWE",
  )
} else {
  (
    title: "INVOICE",
    number: "Number",
    issued: "Date",
    store: "Store",
    to: "Bill to",
    phone: "Phone",
    tin: "TIN",
    location: "Location",
    no: "No",
    product: "Product",
    unit: "Unit",
    qty: "Qty",
    price: "Unit price",
    total: "Amount",
    subtotal: "Subtotal",
    discount: "Discount",
    grand: "Total",
    paid: "Paid",
    balance: "Balance due",
    debt: "Debt as of",
    due: "Payment date",
    once: "To be paid at once",
    parts: "To be paid in installments",
    notes: "Notes",
    by: "Sold by",
    reversed: "REVERSED",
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
  background: if data.reversed {
    rotate(-30deg, text(size: 72pt, weight: "bold", fill: rgb(180, 40, 40, 40), t.reversed))
  },
)
#set text(font: base-font, size: 10pt, fill: ink, number-type: "lining")
#set par(justify: false)

#grid(
  columns: (1fr, auto),
  align: (left + horizon, right + bottom),
  grid(
    columns: 2,
    column-gutter: 8pt,
    align: horizon,
    image("logo.png", width: 24mm),
    wordmark(data.company),
  ),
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
    text(fill: muted, t.store), data.store,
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
    [#l.name],
    l.unit,
    l.qty,
    l.unit_price,
    l.total,
  )).flatten(),
)

#v(6pt)
#align(right, block(width: 50%)[
  #set text(size: 9.5pt)
  #grid(
    columns: (1fr, auto),
    column-gutter: 12pt,
    row-gutter: 6pt,
    align: (left + horizon, right + horizon),
    ..if data.discount != none {
      (
        text(fill: muted, t.subtotal), data.subtotal,
        text(fill: muted, t.discount + " (" + data.discount.percent + "%)"), "-" + data.discount.amount,
      )
    } else { () },
  )
  #v(2pt)
  #line(length: 100%, stroke: 0.8pt + brand)
  #v(-2pt)
  #grid(
    columns: (1fr, auto),
    column-gutter: 12pt,
    row-gutter: 6pt,
    align: (left + horizon, right + horizon),
    text(weight: "bold", t.grand + " (" + data.currency + ")"),
    text(weight: "bold", size: 12pt, data.total),
    ..if not data.reversed {
      (
        text(fill: muted, t.paid), data.paid,
        text(weight: "bold", t.balance), text(weight: "bold", data.balance),
      )
    } else { () },
  )
])

#if data.debt.len() > 0 and not data.reversed [
  #v(12pt)
  #block(breakable: false)[
    #text(size: 8pt, fill: muted, upper(t.debt + " " + data.as_of))
    #h(1fr)
    #text(size: 8.5pt, fill: muted, if data.debt.len() == 1 { t.once } else { t.parts })
    #v(-4pt)
    #table(
      columns: (1fr, auto),
      stroke: (x, y) => if y == 0 { (bottom: 0.8pt + brand) } else { (bottom: 0.4pt + rule) },
      inset: (x: 5pt, y: 5pt),
      align: (left, right),
      ..(t.due, t.total + " (" + data.currency + ")").map(h => text(size: 8.5pt, weight: "bold", fill: muted, h)),
      ..data.debt.map(d => (d.due, d.amount)).flatten(),
    )
  ]
]

#if data.notes != none [
  #v(12pt)
  #text(size: 8pt, fill: muted, upper(t.notes)) \
  #data.notes
]

#v(18pt)
#text(size: 9pt)[#t.by: #data.seller]
