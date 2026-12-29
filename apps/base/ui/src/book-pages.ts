/** Leafing through a finished book. */
import { bookPartUrl, type OpenBook } from "./api";
import { isCover, partLabel } from "./books-logic";
import { PageTurner, type TurnerHost } from "./page-turner";

export class BookPages extends PageTurner<OpenBook> {
  constructor(host: TurnerHost<OpenBook>) {
    const leaves = {
      id: ({ entry }: OpenBook) => entry.id,
      parts: ({ parts }: OpenBook) => parts,
      url: ({ entry, parts }: OpenBook, at: number, width: number) => bookPartUrl(entry.id, at, parts[at]!.key, width),
      label: ({ parts }: OpenBook, at: number) => partLabel(parts, at),
      single: ({ parts }: OpenBook, at: number) => isCover(parts, at),
      leftOut: ({ parts }: OpenBook, at: number) => parts[at]?.left_out === true,
    };
    super("book", leaves, host);
  }
}
