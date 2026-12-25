import type { AnalyzeRequest } from "./provider.ts";

const MAX_LINES_AT_ONCE = 100;
const MAX_LINE_CHARACTERS = 2000;
/** Room for a line's number. */
const LINE_LABEL_CHARACTERS = 8;
/** What a hunk is cut into at most, so that its pieces fill the parts well. */
const MAX_HUNK_CHARACTERS = 8000;

type FileContext = AnalyzeRequest["files"][number];
type Hunk = FileContext["hunks"][number];

/** As much of one file as the model reads at once. */
export interface Part {
  readonly file: FileContext;
  readonly hunks: readonly Hunk[];
}

/** About how many characters a line takes in a question, with its number. */
const shownLength = (line: string | undefined): number =>
  line === undefined ? 0 : Math.min(line.length, MAX_LINE_CHARACTERS) + LINE_LABEL_CHARACTERS;

/** A long hunk in pieces that the model can read, with the same lines of both sides in each. */
const cut = (hunk: Hunk): readonly Hunk[] => {
  const longest = Math.max(hunk.oldLines.length, hunk.newLines.length);
  const pieces: Hunk[] = [];
  let from = 0;
  while (from < longest) {
    let to = from;
    let size = 0;
    while (to < longest && to - from < MAX_LINES_AT_ONCE) {
      size += shownLength(hunk.oldLines[to]) + shownLength(hunk.newLines[to]);
      // One line of each side always fits.
      if (to > from && size > MAX_HUNK_CHARACTERS) {
        break;
      }
      to += 1;
    }
    const oldLines = hunk.oldLines.slice(from, to);
    const newLines = hunk.newLines.slice(from, to);
    const range = {
      oldStart: hunk.range.oldStart + from,
      oldCount: oldLines.length,
      newStart: hunk.range.newStart + from,
      newCount: newLines.length,
    };
    pieces.push({ oldLines, newLines, range });
    from = to;
  }
  return pieces;
};

const numbered = (lines: readonly string[], start: number): string =>
  lines
    .map((line, index) =>
      line.length > MAX_LINE_CHARACTERS
        ? `${start + index}| ${line.slice(0, MAX_LINE_CHARACTERS)} [the rest of this line is not shown]`
        : `${start + index}| ${line}`,
    )
    .join("\n");

const describeHunk = ({ newLines, oldLines, range }: Hunk): string =>
  `Before (old):\n${numbered(oldLines, range.oldStart)}\nAfter (new):\n${numbered(newLines, range.newStart)}`;

/** The change in parts of about `partCharacters`, each from one file. */
export const partsOf = (files: readonly FileContext[], partCharacters: number): readonly Part[] =>
  files.flatMap((file) => {
    const parts: Hunk[][] = [];
    let room = 0;
    for (const hunk of file.hunks.flatMap(cut)) {
      const size = describeHunk(hunk).length;
      const last = parts.at(-1);
      if (last === undefined || size > room) {
        parts.push([hunk]);
        room = partCharacters - size;
      } else {
        last.push(hunk);
        room -= size;
      }
    }
    return parts.map((hunks) => ({ file, hunks }));
  });

const cutPlacesIn = (
  path: string | null | undefined,
  lines: readonly string[],
  start: number,
): readonly string[] =>
  lines.flatMap((line, index) =>
    line.length > MAX_LINE_CHARACTERS ? [`${path ?? "unknown"}:${start + index}`] : [],
  );

/** The lines that are too long to be shown whole. */
export const cutLines = ({ file, hunks }: Part): readonly string[] =>
  hunks.flatMap(({ newLines, oldLines, range }) => [
    ...cutPlacesIn(file.newPath, newLines, range.newStart),
    ...cutPlacesIn(file.oldPath, oldLines, range.oldStart),
  ]);

export const describePart = ({ file, hunks }: Part): string =>
  `File: ${file.newPath ?? file.oldPath ?? "unknown"} (${file.status})\n\n${hunks.map(describeHunk).join("\n\n")}`;
