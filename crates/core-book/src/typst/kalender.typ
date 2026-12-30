// The pages of a calendar. What stands where, in millimetres on the page, comes
// ready from calendar/render.rs in calendar.json; texts are only data.

#let calendar = json("calendar.json")

#set document(title: calendar.title, date: none)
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

#let dot-radius = 0.7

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

#set page(
  width: 297mm,
  height: 210mm,
  margin: 0mm,
  bleed: calendar.bleed * 1mm,
)

#for it in calendar.pages {
  page(fill: rgb(it.colour), {
    for photo in it.photos {
      place(
        dx: photo.x * 1mm,
        dy: photo.y * 1mm,
        image(photo.file, width: photo.w * 1mm, height: photo.h * 1mm, fit: "stretch"),
      )
    }
    for line in it.lines { line-of-text(line) }
    for (x, y) in it.dots {
      place(
        dx: (x - dot-radius) * 1mm,
        dy: (y - dot-radius) * 1mm,
        circle(radius: dot-radius * 1mm, fill: rgb(it.warm)),
      )
    }
  })
}
