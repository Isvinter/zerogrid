// The pages of a review. What stands where, in millimetres on the page, comes ready
// from review/render.rs in review.json; texts are only data.

#let review = json("review.json")

#set document(title: review.title, date: none)
// A line is placed by its baseline.
#set text(
  font: "Lato",
  fallback: false,
  lang: "de",
  hyphenate: false,
  top-edge: "baseline",
  bottom-edge: "baseline",
  number-type: "lining",
)

// Measured without a width, so it is always one line.
#let line-of-text(it) = context {
  let body = for part in it.parts {
    h(part.gap * 1mm)
    text(
      size: part.size * 1mm,
      weight: if part.bold { "bold" } else { "regular" },
      fill: rgb(part.ink),
      part.text,
    )
  }
  let wide = measure(body).width
  place(dx: it.x * 1mm - it.anchor * wide, dy: it.y * 1mm, box(width: wide, body))
}

#let way(it) = {
  let (first, ..others) = it.points.map(((x, y)) => (x * 1mm, y * 1mm))
  place(curve(
    stroke: (paint: rgb(it.ink), thickness: it.thickness * 1mm, cap: "round", join: "round"),
    curve.move(first),
    ..others.map(p => curve.line(p)),
  ))
}

#set page(
  width: 297mm,
  height: 210mm,
  margin: 0mm,
  bleed: review.bleed * 1mm,
)

#for it in review.pages {
  page(fill: rgb(it.colour), {
    for photo in it.photos {
      place(
        dx: photo.x * 1mm,
        dy: photo.y * 1mm,
        image(photo.file, width: photo.w * 1mm, height: photo.h * 1mm, fit: "stretch"),
      )
    }
    for area in it.areas {
      place(
        dx: area.x * 1mm,
        dy: area.y * 1mm,
        rect(width: area.w * 1mm, height: area.h * 1mm, fill: rgb(area.ink)),
      )
    }
    for line in it.ways { way(line) }
    for line in it.lines { line-of-text(line) }
  })
}
