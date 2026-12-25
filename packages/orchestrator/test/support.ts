import type { AnalyzeRequest } from "../src/provider.ts";

/** A request for the demo change. The mock looks at the head only. */
export const demoRequest: AnalyzeRequest = {
  type: "analyze",
  reviewId: "review_1",
  runId: "run_1",
  snapshot: {
    baseSha: "53f616446c0ae68eea7829072671830085962f51",
    headSha: "c403afba81b75b9d326418e0aed7b6f1a39d98df",
  },
  files: [],
};

/** A changed file with `lines` lines from 11 before the change, and from 21 after it. */
export const file = (path: string, lines: number): AnalyzeRequest["files"][number] => ({
  oldPath: path,
  newPath: path,
  status: "modified",
  hunks: [
    {
      range: { oldStart: 11, oldCount: lines, newStart: 21, newCount: lines },
      oldLines: Array.from({ length: lines }, (_, index) => `old ${index}`),
      newLines: Array.from({ length: lines }, (_, index) => `new ${index}`),
    },
  ],
});
