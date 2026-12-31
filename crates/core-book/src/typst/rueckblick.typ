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

// A line on a map goes through the middle between its points and turns towards each of
// them, else one could see the net they stand on.
#let soft-way(it) = {
  let points = it.points.map(((x, y)) => (x * 1mm, y * 1mm))
  let middle(a, b) = ((a.at(0) + b.at(0)) / 2, (a.at(1) + b.at(1)) / 2)
  let turns = range(1, points.len() - 1).map(i => curve.quad(
    points.at(i),
    middle(points.at(i), points.at(i + 1)),
  ))
  place(curve(
    stroke: (paint: rgb(it.ink), thickness: 0.7mm, cap: "round", join: "round"),
    curve.move(points.first()),
    ..turns,
    curve.line(points.last()),
  ))
}

// Written twice, first with a light seam that hides what is below.
#let name-on-map(it, seam: 1mm) = {
  {
    set text(stroke: (paint: rgb("#f1f5ee"), thickness: seam, join: "round"))
    line-of-text(it)
  }
  line-of-text(it)
}

// A map or the legend, which nothing on it leaves.
#let map-sheet(it) = place(dx: it.x * 1mm, dy: it.y * 1mm, box(
  width: it.w * 1mm,
  height: it.h * 1mm,
  fill: rgb(it.ground),
  clip: true,
  {
    if it.relief != none {
      place(image(it.relief, width: it.w * 1mm, height: it.h * 1mm, fit: "stretch"))
    }
    for line in it.ways { soft-way(line) }
    for dot in it.dots {
      let radius = dot.size / 2
      place(
        dx: (dot.x - radius) * 1mm,
        dy: (dot.y - radius) * 1mm,
        circle(radius: radius * 1mm, fill: rgb(dot.ink), stroke: 0.25mm + white),
      )
    }
    for line in it.names { name-on-map(line) }
    if it.credit != none { name-on-map(it.credit, seam: 0.4mm) }
    if it.framed {
      place(rect(width: 100%, height: 100%, stroke: 1.6mm + white))
    }
  },
))

#set page(
  width: 297mm,
  height: 210mm,
  margin: 0mm,
  bleed: review.bleed * 1mm,
)

#for it in review.pages {
  page(fill: rgb(it.colour), {
    for map in it.maps { map-sheet(map) }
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
