/**
 * The bar chart of the statistics, hand-drawn as SVG like `profile-chart.ts`.
 * Drawing only: the values come from the core. No imports, so that
 * `node --test` can load the geometry without a page.
 */

const SVG = "http://www.w3.org/2000/svg";
const WIDTH = 300;
/** Height of the bars at their largest. */
const BARS = 90;
/** Room under the bars for their labels. */
const LABELS = 16;
/** Space between two bars, as a share of the room of one bar. */
const GAP = 0.25;
/** Up to this many bars each has its label; with more, only every few. */
const ALL_LABELS = 12;
/** About as many labels as stand under a chart with more bars. */
const SOME_LABELS = 7;

/** Heights 0..1 of the bars; all 0 when nothing is finite and positive. */
export function barHeights(values: number[]): number[] {
  const usable = values.map((value) => (Number.isFinite(value) && value > 0 ? value : 0));
  const largest = usable.reduce((most, value) => Math.max(most, value), 0);
  return usable.map((value) => (largest > 0 ? value / largest : 0));
}

/**
 * Draws one bar per value into `svg`, `labels` under them (only every few with
 * many bars; the last one always) and `title(i)` as the text shown over bar `i`.
 */
export function renderBars(svg: SVGSVGElement, values: number[], labels: string[], title: (i: number) => string): void {
  const heights = barHeights(values);
  const count = heights.length;
  svg.setAttribute("viewBox", `0 0 ${WIDTH} ${BARS + LABELS}`);
  svg.classList.add("zg-bars");
  const room = count > 0 ? WIDTH / count : WIDTH;
  const width = room * (1 - GAP);
  const step = count <= ALL_LABELS ? 1 : Math.ceil(count / SOME_LABELS);
  const parts: SVGElement[] = [];
  const base = document.createElementNS(SVG, "line");
  base.setAttribute("class", "zg-bars-base");
  base.setAttribute("x1", "0");
  base.setAttribute("x2", String(WIDTH));
  base.setAttribute("y1", String(BARS));
  base.setAttribute("y2", String(BARS));
  parts.push(base);
  heights.forEach((height, i) => {
    const left = i * room + (room - width) / 2;
    // The whole column answers to the pointer, so that a low bar shows its value too.
    const column = document.createElementNS(SVG, "g");
    const tip = document.createElementNS(SVG, "title");
    tip.textContent = title(i);
    const hit = document.createElementNS(SVG, "rect");
    hit.setAttribute("class", "zg-bars-hit");
    hit.setAttribute("x", (i * room).toFixed(2));
    hit.setAttribute("y", "0");
    hit.setAttribute("width", room.toFixed(2));
    hit.setAttribute("height", String(BARS));
    column.append(tip, hit);
    if (height > 0) {
      // A value above zero stays visible, however small it is beside the largest.
      const tall = Math.max(height * BARS, 1);
      const bar = document.createElementNS(SVG, "rect");
      bar.setAttribute("class", "zg-bars-bar");
      bar.setAttribute("x", left.toFixed(2));
      bar.setAttribute("y", (BARS - tall).toFixed(2));
      bar.setAttribute("width", width.toFixed(2));
      bar.setAttribute("height", tall.toFixed(2));
      bar.setAttribute("rx", String(Math.min(2, width / 2)));
      column.append(bar);
    }
    parts.push(column);
    if ((count - 1 - i) % step === 0) {
      const label = document.createElementNS(SVG, "text");
      label.setAttribute("class", "zg-bars-label");
      label.setAttribute("x", (i * room + room / 2).toFixed(2));
      label.setAttribute("y", String(BARS + LABELS - 4));
      label.setAttribute("text-anchor", "middle");
      label.textContent = labels[i] ?? "";
      parts.push(label);
    }
  });
  svg.replaceChildren(...parts);
}
