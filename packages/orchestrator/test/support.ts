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
