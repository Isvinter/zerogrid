/** The colours of the tours on the map, in the list and in the legend. */

/** The selected tour; the same violet as in Trail. */
export const SELECTED_TOUR_COLOR = "#733bd9";

/** The other tours on the map, taken in this order. */
export const TICKED_TOUR_COLORS: readonly string[] = ["#1c7ed6", "#f08c00", "#2f9e44", "#0c8599", "#343a40"];

/** Gives each ticked tour a colour, which it keeps until it is unticked. */
export class TickedColors {
  private readonly taken = new Map<string, string>();

  /** Gives a tour the least used colour, the first of them if there are several. */
  add(id: string): void {
    if (this.taken.has(id)) return;
    const used = [...this.taken.values()];
    const uses = TICKED_TOUR_COLORS.map((color) => used.filter((other) => other === color).length);
    this.taken.set(id, TICKED_TOUR_COLORS[uses.indexOf(Math.min(...uses))]!);
  }

  remove(id: string): void {
    this.taken.delete(id);
  }

  get(id: string): string | undefined {
    return this.taken.get(id);
  }
}
