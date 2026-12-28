// The pages of the style "Tourenbuch". What stands where, in millimetres on the
// double page, comes ready from render.rs in book.json; texts are only data.

#let book = json("book.json")
#let page-width = 297
#let page-height = 210

#let blue = rgb("#1f4aa8")
#let thread = rgb("#2f58af")
#let red = rgb("#c8202b")
#let grey = rgb("#555555")
#let pale = rgb("#dfe6f3")
#let hairline = rgb("#bcc8de")

#set document(title: book.title, date: none)
// A line is exactly as high as its size, so that the areas can be reckoned.
#set text(
  font: "TeX Gyre Schola",
  fallback: false,
  lang: "de",
  hyphenate: false,
  top-edge: 0.75em,
  bottom-edge: -0.25em,
)
#set par(leading: 0.35em, spacing: 0.35em, justify: false)

// Size in mm, the look, and how the text is put together. Marks belong to the
// first and the last word. `least`: how small, in percent, words of the user may
// get before they are cut short.
#let plain(it, body) = body
#let styles = (
  title: (size: 13, look: text.with(fill: white), at: center, whole: plain, least: 45),
  period: (size: 5, look: text.with(fill: white), at: center, whole: plain),
  heading: (size: 8.5, look: text.with(fill: blue, weight: "bold"), at: left, whole: plain),
  body: (size: 4.8, look: text.with(fill: black), at: left, whole: plain, least: 40),
  caption: (
    size: 3.8,
    least: 35,
    look: text.with(fill: grey),
    at: left,
    whole: (it, body) => {
      if it.clock != none { text(fill: blue, weight: "bold", it.clock) }
      if it.clock != none and it.text != "" { " " }
      body
    },
  ),
  quote: (
    size: 5.4,
    least: 50,
    look: text.with(fill: blue, style: "italic"),
    at: left,
    whole: plain,
    marks: ("„", "“"),
  ),
  hour: (size: 3.6, look: text.with(fill: grey), at: center, whole: plain),
  name: (size: 5, look: text.with(fill: grey), at: left, whole: plain),
  // The names of tours in a table and, in up to two lines, below their ways.
  // Beside others in the same line, so also a smaller one keeps the baseline.
  entry: (size: 5, look: text.with(fill: black), at: left, whole: plain, baseline: true),
  way: (size: 3.8, look: text.with(fill: grey), at: center, whole: plain, baseline: true),
  column: (size: 5, look: text.with(fill: grey), at: right, whole: plain),
  value: (size: 5, look: text.with(fill: black), at: right, whole: plain),
)

// 100 % to 70 %.
#let steps = range(100, 69, step: -5).map(n => n / 100)

// Smaller ones, only where a text would be cut short otherwise.
#let smaller(style) = range(65, style.at("least", default: 70) - 1, step: -5).map(n => n / 100)

// A text in an area `height` mm high: with the first of the sizes at which it
// fits, else with words broken that are wider than the area. Then the same with
// the smaller sizes, and last without its own lines. If it does not fit at all
// it is cut short, or `none` without `cut`. Needs a context.
#let fit(it, height, sizes, cut: true) = {
  let style = styles.at(it.style)
  let (open, close) = style.at("marks", default: ("", ""))
  let set-at(scale, body) = (style.look)(size: style.size * scale * 1mm, body)
  let wide(scale, word) = measure(set-at(scale, word)).width > it.w * 1mm
  let whole(scale, body) = block(
    width: it.w * 1mm,
    align(style.at, set-at(scale, (style.whole)(it, body))),
  )
  let low(scale, body) = measure(whole(scale, body)).height <= height * 1mm + 0.01pt
  // A zero width space allows a break after each character, but no mark and no
  // "…" may stand alone.
  let breakable(word) = {
    word.clusters().join("\u{200b}").replace("„\u{200b}", "„").replace(regex("\u{200b}([“…])"), m => {
      m.captures.first()
    })
  }
  let broken(scale, string) = {
    string
      .split("\n")
      .map(line => line
        .split(" ")
        .map(word => if wide(scale, word) { breakable(word) } else { word })
        .join(" "))
      .join("\n")
  }
  let string = open + it.text + close
  let words = string.split(regex("[ \n]")).dedup()
  let lined = if "\n" in string { (string, string.replace(regex("\n+"), " ")) } else { (string,) }

  for string in lined {
    for sizes in if cut { (sizes, smaller(style)) } else { (sizes,) } {
      let scale = sizes.find(s => words.all(w => not wide(s, w)) and low(s, string))
      if scale != none { return whole(scale, string) }
      let scale = sizes.find(s => low(s, broken(s, string)))
      if scale != none { return whole(scale, broken(scale, string)) }
    }
  }
  if not cut { return none }

  let scale = sizes.last()
  let characters = it.text.clusters()
  let short(n) = broken(scale, open + characters.slice(0, n).join("").trim() + "…" + close)
  let (fits, too-long) = (1, characters.len())
  while too-long - fits > 1 {
    let middle = calc.quo(fits + too-long, 2)
    if low(scale, short(middle)) { fits = middle } else { too-long = middle }
  }
  whole(scale, short(fits))
}

// The title of the book with the period below it. A title too long for one line
// takes two small ones, and the period moves down.
#let titled(it) = context {
  let line = styles.title.size
  let (title, below) = (fit(it, line, steps, cut: false), it.below)
  if title == none {
    let smallest = steps.last()
    title = fit(it, line * smallest * 2.35, (smallest,))
    below = measure(title).height / 1mm + it.below - line
  }
  place(title)
  let period = (style: "period", w: it.w, text: it.period)
  place(dy: below * 1mm, fit(period, styles.period.size, steps))
}

#let points(list) = list.map(((x, y)) => (x * 1mm, y * 1mm))

#let way(list, thickness) = {
  let (first, ..others) = points(list)
  curve(
    stroke: (paint: blue, thickness: thickness, cap: "round", join: "round"),
    curve.move(first),
    ..others.map(p => curve.line(p)),
  )
}

#let mark(at, radius, ..look) = {
  let (x, y) = at
  place(dx: (x - radius) * 1mm, dy: (y - radius) * 1mm, circle(radius: radius * 1mm, ..look))
}

#let drawn = (
  photo: it => image(it.file, width: it.w * 1mm, height: it.h * 1mm, fit: "stretch"),
  text: it => context {
    let (style, body) = (styles.at(it.style), fit(it, it.h, steps))
    if style.at("baseline", default: false) {
      let high = measure(body).height
      // Of two lines the first one keeps it.
      let line = if high > style.size * 1mm + 0.01pt { high / 2.35 } else { high }
      move(dy: 0.75 * (style.size * 1mm - line), body)
    } else { body }
  },
  title: it => titled((style: "title", ..it)),
  axis: it => rect(width: it.w * 1mm, height: it.h * 1mm, fill: blue),
  // A stroke: a filled area this thin can vanish on a screen.
  rule: it => line(length: it.w * 1mm, stroke: it.h * 1mm + hairline),
  dot: it => ellipse(width: it.w * 1mm, height: it.h * 1mm, fill: red),
  track: it => {
    for section in it.sections.filter(s => s.len() > 1) { place(way(section, 0.7mm)) }
    // The start fits into the ring of the goal: a round tour shows both.
    mark(it.goal, 2.3, fill: white, stroke: 0.7mm + blue)
    mark(it.start, 1.4, fill: blue)
  },
  // Its source is named on it, always in the same size, that is 6.5 pt.
  map: it => box(width: it.w * 1mm, height: it.h * 1mm, {
    place(image(it.file, width: 100%, height: 100%, fit: "stretch"))
    if it.credit != "" {
      let credit = text(size: 2.3mm, fill: grey, it.credit)
      place(bottom + right, box(fill: white, inset: 0.8mm, credit))
    }
  }),
  profile: it => {
    let (first, last) = (it.points.first(), it.points.last())
    place(polygon(
      fill: pale,
      ..points(((first.at(0), it.h), ..it.points, (last.at(0), it.h))),
    ))
    place(way(it.points, 0.4mm))
  },
)

// What of a double page is on the page that starts `from` mm from its left edge.
#let part(items, from) = {
  for it in items {
    if it.x < from + page-width + book.bleed and it.x + it.w > from - book.bleed {
      place(dx: (it.x - from) * 1mm, dy: it.y * 1mm, (drawn.at(it.kind))(it))
    }
  }
}

#set page(
  width: page-width * 1mm,
  height: page-height * 1mm,
  margin: 0mm,
  bleed: book.bleed * 1mm,
)

// A page of the cover: blue, with threads as in linen, also in the bleed.
#let cover(body) = page(fill: blue, {
  let pitch = 1
  for n in range(calc.ceil((page-height + 2 * book.bleed) / pitch)) {
    place(
      dx: -book.bleed * 1mm,
      dy: (n * pitch - book.bleed) * 1mm,
      line(length: (page-width + 2 * book.bleed) * 1mm, stroke: 0.3mm + thread),
    )
  }
  body
})

#if book.cover != none { cover(part(book.cover, 0)) }
#for spread in book.spreads {
  page(part(spread, 0))
  page(part(spread, page-width))
}
#if book.back { cover(none) }
