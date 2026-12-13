// Shared look for generated documents. Fonts come from typst-assets (embedded in the binary).
#let brand = rgb("#6F5420")
#let accent = rgb("#2BFF88")
#let ink = rgb("#1F1A14")
#let muted = rgb("#6B6258")
#let rule = rgb("#D9D2C7")
#let base-font = "Libertinus Serif"

#let data = json(bytes(sys.inputs.data))

#let wordmark(company, size: 18pt) = text(font: base-font, weight: "bold", size: size, fill: brand, company)
