// Generated from schema/contract.schema.json by `just update-contract`. Don't edit.
/* oxlint-disable no-control-regex -- the patterns refuse control characters on purpose */
import * as Schema from "effect/Schema";

export type ProtocolVersion = string;

export const ProtocolVersion = Schema.String.annotate({
  description: "A protocol version, written `major.minor`.",
}).check(
  Schema.isPattern(
    new globalThis.RegExp("^(0|[1-9][0-9]{0,4})\\.(0|[1-9][0-9]{0,4})$", "u"),
  ).annotate({
    expected: "a string matching the RegExp ^(0|[1-9][0-9]{0,4})\\.(0|[1-9][0-9]{0,4})$",
    identifier: "ProtocolVersion",
  }),
);

export type Text100 = string;

export const Text100 = Schema.String.check(
  Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }),
)
  .check(
    Schema.isMaxCodePoints(100).annotate({ expected: "a string with at most 100 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp(
        "^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
        "u",
      ),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
      identifier: "Text100",
    }),
  );

export type Greeting = {
  readonly protocolVersion: ProtocolVersion;
  readonly provider: Text100;
  readonly sendsCodeElsewhere: boolean;
};

export const Greeting = Schema.Struct({
  protocolVersion: ProtocolVersion,
  provider: Text100,
  sendsCodeElsewhere: Schema.Boolean.annotate({
    description: "Whether the provider sends what it is given to another machine.",
  }),
}).annotate({
  description: "The orchestrator's first line. Nothing is sent to it before this has been checked.",
  identifier: "Greeting",
});

export type HunkRange = {
  readonly newCount: number;
  readonly newStart: number;
  readonly oldCount: number;
  readonly oldStart: number;
};

export const HunkRange = Schema.Struct({
  newCount: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
  newStart: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
  oldCount: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
  oldStart: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
}).annotate({
  description:
    "Where one hunk is. A count of zero means the hunk has no lines on that side; its start is then\nthe line after which the change applies.",
  identifier: "HunkRange",
});

export type HunkContext = {
  readonly newLines: globalThis.ReadonlyArray<string>;
  readonly oldLines: globalThis.ReadonlyArray<string>;
  readonly range: HunkRange;
};

export const HunkContext = Schema.Struct({
  newLines: Schema.Array(Schema.String),
  oldLines: Schema.Array(Schema.String),
  range: HunkRange,
}).annotate({
  description: "One hunk, with both sides' lines. Lines that look like secrets are replaced.",
  identifier: "HunkContext",
});

export type RepoPath = string;

export const RepoPath = Schema.String.annotate({
  description:
    "A `/`-separated path inside a repository. It can't be absolute or climb out with `..`, so\njoining it to a repository root stays inside the root (symbolic links aside).",
})
  .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
  .check(
    Schema.isMaxCodePoints(4096).annotate({ expected: "a string with at most 4096 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp("^(?!\\/)(?!(?:[\\s\\S]*\\/)?\\.{0,2}(?:\\/|$))[^\\u0000]+$", "u"),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?!\\/)(?!(?:[\\s\\S]*\\/)?\\.{0,2}(?:\\/|$))[^\\u0000]+$",
      identifier: "RepoPath",
    }),
  );

export type FileStatus = "added" | "modified" | "deleted" | "renamed" | "copied" | "type-changed";

export const FileStatus = Schema.Union(
  [
    Schema.Literals(["added", "modified", "deleted", "renamed", "copied"]),
    Schema.Literal("type-changed").annotate({
      description: "The kind of entry changed, such as a file that became a symbolic link.",
    }),
  ],
  { mode: "oneOf" },
).annotate({
  description: "What happened to a file between base and head.",
  identifier: "FileStatus",
});

export type Withheld = "binary" | "over-limit" | "credentials";

export const Withheld = Schema.Union(
  [
    Schema.Literal("binary"),
    Schema.Literal("over-limit").annotate({
      description: "The request had reached its size limit.",
    }),
    Schema.Literal("credentials").annotate({
      description: "The name says that it holds credentials.",
    }),
  ],
  { mode: "oneOf" },
).annotate({ description: "Why a file's content is not sent.", identifier: "Withheld" });

export type FileContext = {
  readonly hunks: globalThis.ReadonlyArray<HunkContext>;
  readonly newPath?: RepoPath | null;
  readonly oldPath?: RepoPath | null;
  readonly status: FileStatus;
  readonly withheld?: Withheld | null;
};

export const FileContext = Schema.Struct({
  hunks: Schema.Array(HunkContext),
  newPath: Schema.optionalKey(Schema.Union([RepoPath, Schema.Null])),
  oldPath: Schema.optionalKey(Schema.Union([RepoPath, Schema.Null])),
  status: FileStatus,
  withheld: Schema.optionalKey(
    Schema.Union([Withheld, Schema.Null]).annotate({
      description: "Why there are no hunks, if there would have been some.",
    }),
  ),
}).annotate({
  description: "The part of one changed file that a provider gets to see.",
  identifier: "FileContext",
});

export type ReviewId = string;

export const ReviewId = Schema.String.annotate({
  description: "One review of one change in one repository, across every push to it.",
})
  .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
  .check(
    Schema.isMaxCodePoints(128).annotate({ expected: "a string with at most 128 code points" }),
  )
  .check(
    Schema.isPattern(new globalThis.RegExp("^[A-Za-z0-9_.:-]+$", "u")).annotate({
      expected: "a string matching the RegExp ^[A-Za-z0-9_.:-]+$",
      identifier: "ReviewId",
    }),
  );

export type RunId = string;

export const RunId = Schema.String.annotate({ description: "One analysis of one snapshot." })
  .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
  .check(
    Schema.isMaxCodePoints(128).annotate({ expected: "a string with at most 128 code points" }),
  )
  .check(
    Schema.isPattern(new globalThis.RegExp("^[A-Za-z0-9_.:-]+$", "u")).annotate({
      expected: "a string matching the RegExp ^[A-Za-z0-9_.:-]+$",
      identifier: "RunId",
    }),
  );

export type ObjectId = string;

export const ObjectId = Schema.String.annotate({
  description:
    "A full Git object name: 40 (SHA-1) or 64 (SHA-256) lowercase hexadecimal characters.\nAbbreviations are refused, because they can become ambiguous.",
}).check(
  Schema.isPattern(new globalThis.RegExp("^([0-9a-f]{40}|[0-9a-f]{64})$", "u")).annotate({
    expected: "a string matching the RegExp ^([0-9a-f]{40}|[0-9a-f]{64})$",
    identifier: "ObjectId",
  }),
);

export type SnapshotRef = { readonly baseSha: ObjectId; readonly headSha: ObjectId };

export const SnapshotRef = Schema.Struct({ baseSha: ObjectId, headSha: ObjectId }).annotate({
  description:
    "The commits an event is about. Docket drops a run whose commits aren't the ones it asked for.",
  identifier: "SnapshotRef",
});

export type HostMessage =
  | {
      readonly files: globalThis.ReadonlyArray<FileContext>;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly snapshot: SnapshotRef;
      readonly type: "analyze";
    }
  | { readonly type: "cancel" };

export const HostMessage = Schema.Union(
  [
    Schema.Struct({
      files: Schema.Array(FileContext),
      reviewId: ReviewId,
      runId: RunId,
      snapshot: SnapshotRef,
      type: Schema.Literal("analyze"),
    }).annotate({ description: "Analyse this change. A process gets one request." }),
    Schema.Struct({ type: Schema.Literal("cancel") }).annotate({
      description: "Stop. So does the end of the input.",
    }),
  ],
  { mode: "oneOf" },
).annotate({ description: "What Docket tells the orchestrator.", identifier: "HostMessage" });

export type EventId = string;

export const EventId = Schema.String.annotate({
  description: "One protocol event. A repeated identifier is a duplicate delivery.",
})
  .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
  .check(
    Schema.isMaxCodePoints(128).annotate({ expected: "a string with at most 128 code points" }),
  )
  .check(
    Schema.isPattern(new globalThis.RegExp("^[A-Za-z0-9_.:-]+$", "u")).annotate({
      expected: "a string matching the RegExp ^[A-Za-z0-9_.:-]+$",
      identifier: "EventId",
    }),
  );

export type ProviderIdentity = {
  readonly model?: Text100 | null;
  readonly name: Text100;
  readonly promptVersion: Text100;
  readonly version: Text100;
};

export const ProviderIdentity = Schema.Struct({
  model: Schema.optionalKey(Schema.Union([Text100, Schema.Null])),
  name: Text100,
  promptVersion: Text100,
  version: Text100,
}).annotate({
  description: "Who analysed the change, and with which instructions.",
  identifier: "ProviderIdentity",
});

export type Stage = "reading-diff" | "collecting-evidence" | "reviewing" | "composing-surface";

export const Stage = Schema.Literals([
  "reading-diff",
  "collecting-evidence",
  "reviewing",
  "composing-surface",
]).annotate({ description: "What a run is doing, for the progress line.", identifier: "Stage" });

export type Progress = {
  readonly completed: number;
  readonly stage: Stage;
  readonly total: number;
};

export const Progress = Schema.Struct({
  completed: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
  stage: Stage,
  total: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
}).annotate({ identifier: "Progress" });

export type ProviderRef = string;

export const ProviderRef = Schema.String.annotate({
  description:
    "A name a provider gives something within one run. Never trusted as a stable identity.",
})
  .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
  .check(
    Schema.isMaxCodePoints(128).annotate({ expected: "a string with at most 128 code points" }),
  )
  .check(
    Schema.isPattern(new globalThis.RegExp("^[A-Za-z0-9_.:-]+$", "u")).annotate({
      expected: "a string matching the RegExp ^[A-Za-z0-9_.:-]+$",
      identifier: "ProviderRef",
    }),
  );

export type LineRange = { readonly endLine: number; readonly startLine: number };

export const LineRange = Schema.Struct({
  endLine: Schema.Number.annotate({ description: "Not before `startLine`.", format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(1).annotate({ expected: "a value greater than or equal to 1" }),
    )
    .check(
      Schema.isLessThanOrEqualTo(4294967295).annotate({
        expected: "a value less than or equal to 4294967295",
      }),
    ),
  startLine: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(1).annotate({ expected: "a value greater than or equal to 1" }),
    )
    .check(
      Schema.isLessThanOrEqualTo(4294967295).annotate({
        expected: "a value less than or equal to 4294967295",
      }),
    ),
}).annotate({ description: "An inclusive, 1-based range of lines.", identifier: "LineRange" });

export type Text4000 = string;

export const Text4000 = Schema.String.check(
  Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }),
)
  .check(
    Schema.isMaxCodePoints(4000).annotate({ expected: "a string with at most 4000 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp(
        "^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
        "u",
      ),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
      identifier: "Text4000",
    }),
  );

export type Side = "old" | "new";

export const Side = Schema.Literals(["old", "new"]).annotate({
  description: "Which version of a changed file: before the change, or after it.",
  identifier: "Side",
});

export type EvidenceProposal = {
  readonly evidenceRef: ProviderRef;
  readonly lines: LineRange;
  readonly note?: Text4000 | null;
  readonly path: RepoPath;
  readonly quote?: Text4000 | null;
  readonly side: Side;
};

export const EvidenceProposal = Schema.Struct({
  evidenceRef: ProviderRef,
  lines: LineRange,
  note: Schema.optionalKey(Schema.Union([Text4000, Schema.Null])),
  path: RepoPath,
  quote: Schema.optionalKey(
    Schema.Union([Text4000, Schema.Null]).annotate({
      description:
        "What the provider believes the lines say. Docket compares it with the real text.",
    }),
  ),
  side: Side,
}).annotate({
  description:
    "Lines a provider wants to cite. It can't claim a test result or a tool run: there is no way to\nsay so.",
  identifier: "EvidenceProposal",
});

export type FindingCategory =
  | "security"
  | "behavior"
  | "contract"
  | "error-handling"
  | "concurrency"
  | "data-migration"
  | "configuration"
  | "tests"
  | "maintainability";

export const FindingCategory = Schema.Literals([
  "security",
  "behavior",
  "contract",
  "error-handling",
  "concurrency",
  "data-migration",
  "configuration",
  "tests",
  "maintainability",
]).annotate({ identifier: "FindingCategory" });

export type ConfidencePercent = number;

export const ConfidencePercent = Schema.Number.annotate({
  description:
    "The producer's estimate that the claim holds, as a whole percentage. It is not calibrated.",
  format: "uint8",
})
  .check(Schema.isInt().annotate({ expected: "an integer" }))
  .check(
    Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
  )
  .check(
    Schema.isLessThanOrEqualTo(100).annotate({
      expected: "a value less than or equal to 100",
      identifier: "ConfidencePercent",
    }),
  );

export type Severity = "info" | "low" | "medium" | "high" | "critical";

export const Severity = Schema.Literals(["info", "low", "medium", "high", "critical"]).annotate({
  description: "How bad it would be if the claim holds. Ordered from least to most severe.",
  identifier: "Severity",
});

export type Text200 = string;

export const Text200 = Schema.String.check(
  Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }),
)
  .check(
    Schema.isMaxCodePoints(200).annotate({ expected: "a string with at most 200 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp(
        "^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
        "u",
      ),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
      identifier: "Text200",
    }),
  );

export type FindingProposal = {
  readonly category: FindingCategory;
  readonly claim: Text4000;
  readonly confidence: ConfidencePercent;
  readonly evidenceRefs: globalThis.ReadonlyArray<ProviderRef>;
  readonly findingRef: ProviderRef;
  readonly hypothesis?: Text4000 | null;
  readonly severity: Severity;
  readonly suggestedVerification?: Text4000 | null;
  readonly title: Text200;
};

export const FindingProposal = Schema.Struct({
  category: FindingCategory,
  claim: Text4000,
  confidence: ConfidencePercent,
  evidenceRefs: Schema.Array(ProviderRef)
    .annotate({ description: "Evidence proposed earlier in the run, the most important first." })
    .check(Schema.isMaxLength(32).annotate({ expected: "a value with a length of at most 32" })),
  findingRef: ProviderRef,
  hypothesis: Schema.optionalKey(Schema.Union([Text4000, Schema.Null])),
  severity: Severity,
  suggestedVerification: Schema.optionalKey(Schema.Union([Text4000, Schema.Null])),
  title: Text200,
}).annotate({ identifier: "FindingProposal" });

export type SurfaceProposal = { readonly document: Schema.Json; readonly surfaceRef: ProviderRef };

export const SurfaceProposal = Schema.Struct({
  document: Schema.Json.annotate({ expected: "JSON value" }),
  surfaceRef: ProviderRef,
}).annotate({
  description: "A generated panel. The document is opaque here; the surface catalog validates it.",
  identifier: "SurfaceProposal",
});

export type Usage = {
  readonly costMicros?: number | null;
  readonly inputTokens: number;
  readonly outputTokens: number;
};

export const Usage = Schema.Struct({
  costMicros: Schema.optionalKey(
    Schema.Union([
      Schema.Int.check(
        Schema.isGreaterThanOrEqualTo(0).annotate({
          expected: "a value greater than or equal to 0",
        }),
      ),
      Schema.Null,
    ]).annotate({ description: "Millionths of a US dollar.", format: "uint32" }),
  ),
  inputTokens: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
  outputTokens: Schema.Number.annotate({ format: "uint32" })
    .check(Schema.isInt().annotate({ expected: "an integer" }))
    .check(
      Schema.isGreaterThanOrEqualTo(0).annotate({ expected: "a value greater than or equal to 0" }),
    ),
}).annotate({ description: "What a run consumed, when the provider says.", identifier: "Usage" });

export type Completion = { readonly gaps?: Text4000 | null; readonly usage?: Usage | null };

export const Completion = Schema.Struct({
  gaps: Schema.optionalKey(
    Schema.Union([Text4000, Schema.Null]).annotate({
      description:
        "What of the change was not analysed, in words. Without it, everything was that was sent.",
    }),
  ),
  usage: Schema.optionalKey(Schema.Union([Usage, Schema.Null])),
}).annotate({ identifier: "Completion" });

export type FailureCategory =
  | "timeout"
  | "rate-limited"
  | "internal"
  | "unavailable"
  | "rejected"
  | "protocol"
  | "interrupted";

export const FailureCategory = Schema.Union(
  [
    Schema.Literals(["timeout", "rate-limited", "internal"]),
    Schema.Literal("unavailable").annotate({
      description: "The provider could not be reached, or stopped answering.",
    }),
    Schema.Literal("rejected").annotate({ description: "The provider refused the request." }),
    Schema.Literal("protocol").annotate({
      description:
        "The provider broke the protocol: a malformed, oversized or out-of-order message.",
    }),
    Schema.Literal("interrupted").annotate({
      description: "Docket closed while the run was in progress.",
    }),
  ],
  { mode: "oneOf" },
).annotate({ description: "Why a run failed.", identifier: "FailureCategory" });

export type Failure = {
  readonly category: FailureCategory;
  readonly message: Text4000;
  readonly retryable: boolean;
};

export const Failure = Schema.Struct({
  category: FailureCategory,
  message: Text4000,
  retryable: Schema.Boolean,
}).annotate({ identifier: "Failure" });

export type Cancellation = { readonly [x: string]: never };

export const Cancellation = Schema.Record(Schema.String, Schema.Never).annotate({
  identifier: "Cancellation",
});

export type ProviderEvent =
  | {
      readonly eventId: EventId;
      readonly kind: "run.started";
      readonly payload: ProviderIdentity;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "run.progress";
      readonly payload: Progress;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "evidence.proposed";
      readonly payload: EvidenceProposal;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "finding.proposed";
      readonly payload: FindingProposal;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "surface.proposed";
      readonly payload: SurfaceProposal;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "run.completed";
      readonly payload: Completion;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "run.failed";
      readonly payload: Failure;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    }
  | {
      readonly eventId: EventId;
      readonly kind: "run.cancelled";
      readonly payload: Cancellation;
      readonly protocolVersion: ProtocolVersion;
      readonly reviewId: ReviewId;
      readonly runId: RunId;
      readonly sequence: number;
      readonly snapshot: SnapshotRef;
    };

export const ProviderEvent = Schema.Union(
  [
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("run.started"),
      payload: ProviderIdentity,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }).annotate({ description: "Always first." }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("run.progress"),
      payload: Progress,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("evidence.proposed"),
      payload: EvidenceProposal,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("finding.proposed"),
      payload: FindingProposal,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("surface.proposed"),
      payload: SurfaceProposal,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("run.completed"),
      payload: Completion,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }).annotate({ description: "One of the last three is always the last event." }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("run.failed"),
      payload: Failure,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
    Schema.Struct({
      eventId: EventId,
      kind: Schema.Literal("run.cancelled"),
      payload: Cancellation,
      protocolVersion: ProtocolVersion,
      reviewId: ReviewId,
      runId: RunId,
      sequence: Schema.Number.annotate({
        description: "Counts from 0 without gaps.",
        format: "uint32",
      })
        .check(Schema.isInt().annotate({ expected: "an integer" }))
        .check(
          Schema.isGreaterThanOrEqualTo(0).annotate({
            expected: "a value greater than or equal to 0",
          }),
        ),
      snapshot: SnapshotRef,
    }),
  ],
  { mode: "oneOf" },
).annotate({ description: "One message from a provider.", identifier: "ProviderEvent" });

export type CatalogVersion = "1";

export const CatalogVersion = Schema.Literal("1").annotate({
  description: "The catalogs that exist. A document made for another one is refused.",
  identifier: "CatalogVersion",
});

export type Text120 = string;

export const Text120 = Schema.String.check(
  Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }),
)
  .check(
    Schema.isMaxCodePoints(120).annotate({ expected: "a string with at most 120 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp(
        "^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
        "u",
      ),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
      identifier: "Text120",
    }),
  );

export type Text1000 = string;

export const Text1000 = Schema.String.check(
  Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }),
)
  .check(
    Schema.isMaxCodePoints(1000).annotate({ expected: "a string with at most 1000 code points" }),
  )
  .check(
    Schema.isPattern(
      new globalThis.RegExp(
        "^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
        "u",
      ),
    ).annotate({
      expected:
        "a string matching the RegExp ^(?=[\\s\\S]*\\S)[^\\u0000-\\u0008\\u000b-\\u001f\\u007f-\\u009f]*$",
      identifier: "Text1000",
    }),
  );

export type Tab = { readonly child: ProviderRef; readonly label: Text120 };

export const Tab = Schema.Struct({ child: ProviderRef, label: Text120 }).annotate({
  identifier: "Tab",
});

export type ItemStatus = "looks-fine" | "attention" | "unknown";

export const ItemStatus = Schema.Literals(["looks-fine", "attention", "unknown"]).annotate({
  description: 'What the provider suggests about an item. None of these words says "verified".',
  identifier: "ItemStatus",
});

export type StatusItem = {
  readonly evidence?: ProviderRef | null;
  readonly label: Text120;
  readonly status: ItemStatus;
};

export const StatusItem = Schema.Struct({
  evidence: Schema.optionalKey(Schema.Union([ProviderRef, Schema.Null])),
  label: Text120,
  status: ItemStatus,
}).annotate({ identifier: "StatusItem" });

export type CoverageStatus = "not-applicable" | "test-present" | "test-removed" | "no-test-found";

export const CoverageStatus = Schema.Union(
  [
    Schema.Literal("not-applicable"),
    Schema.Literal("test-present").annotate({ description: "A test for it is there." }),
    Schema.Literal("test-removed").annotate({
      description: "A test for it was there and the change removed it.",
    }),
    Schema.Literal("no-test-found").annotate({ description: "No test for it was found." }),
  ],
  { mode: "oneOf" },
).annotate({ identifier: "CoverageStatus" });

export type MatrixCell = {
  readonly evidence?: ProviderRef | null;
  readonly status: CoverageStatus;
};

export const MatrixCell = Schema.Struct({
  evidence: Schema.optionalKey(Schema.Union([ProviderRef, Schema.Null])),
  status: CoverageStatus,
}).annotate({ identifier: "MatrixCell" });

export type MatrixRow = {
  readonly cells: globalThis.ReadonlyArray<MatrixCell>;
  readonly label: Text120;
};

export const MatrixRow = Schema.Struct({
  cells: Schema.Array(MatrixCell).annotate({ description: "One for each column." }),
  label: Text120,
}).annotate({ identifier: "MatrixRow" });

export type Action =
  | { readonly evidence: ProviderRef; readonly name: "navigate-to-evidence" }
  | { readonly finding: ProviderRef; readonly name: "open-finding" };

export const Action = Schema.Union(
  [
    Schema.Struct({ evidence: ProviderRef, name: Schema.Literal("navigate-to-evidence") }),
    Schema.Struct({ finding: ProviderRef, name: Schema.Literal("open-finding") }),
  ],
  { mode: "oneOf" },
).annotate({
  description:
    "What a button can do. All of it moves around in Docket; nothing decides, writes or publishes.",
  identifier: "Action",
});

export type Component =
  | { readonly text: Text120; readonly type: "heading" }
  | { readonly text: Text1000; readonly type: "paragraph" }
  | { readonly evidence: ProviderRef; readonly type: "code-reference" }
  | { readonly evidence: ProviderRef; readonly type: "evidence-badge" }
  | { readonly label: Text120; readonly type: "metric"; readonly value: Text120 }
  | { readonly children: globalThis.ReadonlyArray<ProviderRef>; readonly type: "stack" }
  | { readonly children: globalThis.ReadonlyArray<ProviderRef>; readonly type: "row" }
  | {
      readonly children: globalThis.ReadonlyArray<ProviderRef>;
      readonly title: Text120;
      readonly type: "section";
    }
  | { readonly tabs: globalThis.ReadonlyArray<Tab>; readonly type: "tabs" }
  | { readonly findings: globalThis.ReadonlyArray<ProviderRef>; readonly type: "finding-list" }
  | { readonly evidence: ProviderRef; readonly type: "diff-excerpt" }
  | { readonly items: globalThis.ReadonlyArray<StatusItem>; readonly type: "status-list" }
  | {
      readonly columns: globalThis.ReadonlyArray<Text120>;
      readonly rows: globalThis.ReadonlyArray<MatrixRow>;
      readonly type: "test-matrix";
    }
  | { readonly action: Action; readonly label: Text120; readonly type: "action" };

export const Component = Schema.Union(
  [
    Schema.Struct({ text: Text120, type: Schema.Literal("heading") }),
    Schema.Struct({ text: Text1000, type: Schema.Literal("paragraph") }),
    Schema.Struct({ evidence: ProviderRef, type: Schema.Literal("code-reference") }).annotate({
      description: "The place a piece of evidence points at, as a link.",
    }),
    Schema.Struct({ evidence: ProviderRef, type: Schema.Literal("evidence-badge") }).annotate({
      description: "How well a piece of evidence matched, by Docket's own check.",
    }),
    Schema.Struct({ label: Text120, type: Schema.Literal("metric"), value: Text120 }),
    Schema.Struct({ children: Schema.Array(ProviderRef), type: Schema.Literal("stack") }),
    Schema.Struct({ children: Schema.Array(ProviderRef), type: Schema.Literal("row") }),
    Schema.Struct({
      children: Schema.Array(ProviderRef),
      title: Text120,
      type: Schema.Literal("section"),
    }),
    Schema.Struct({ tabs: Schema.Array(Tab), type: Schema.Literal("tabs") }),
    Schema.Struct({
      findings: Schema.Array(ProviderRef),
      type: Schema.Literal("finding-list"),
    }).annotate({
      description: "Findings, drawn from Docket's records: a panel can't restate their severity.",
    }),
    Schema.Struct({ evidence: ProviderRef, type: Schema.Literal("diff-excerpt") }).annotate({
      description: "The lines a piece of evidence points at, read from the snapshot.",
    }),
    Schema.Struct({ items: Schema.Array(StatusItem), type: Schema.Literal("status-list") }),
    Schema.Struct({
      columns: Schema.Array(Text120),
      rows: Schema.Array(MatrixRow),
      type: Schema.Literal("test-matrix"),
    }).annotate({
      description: "Which behaviours the test code covers, by reading it. It is not a test result.",
    }),
    Schema.Struct({ action: Action, label: Text120, type: Schema.Literal("action") }),
  ],
  { mode: "oneOf" },
).annotate({ description: "Everything a panel can show.", identifier: "Component" });

export type ComponentNode = { readonly component: Component; readonly id: ProviderRef };

export const ComponentNode = Schema.Struct({ component: Component, id: ProviderRef }).annotate({
  identifier: "ComponentNode",
});

export type SurfaceDocument = {
  readonly catalogVersion: CatalogVersion;
  readonly components: globalThis.ReadonlyArray<ComponentNode>;
  readonly root: ProviderRef;
  readonly title: Text120;
};

export const SurfaceDocument = Schema.Struct({
  catalogVersion: CatalogVersion,
  components: Schema.Array(ComponentNode)
    .check(Schema.isMinLength(1).annotate({ expected: "a value with a length of at least 1" }))
    .check(Schema.isMaxLength(200).annotate({ expected: "a value with a length of at most 200" })),
  root: Schema.suspend((): Schema.Codec<ProviderRef> => ProviderRef).annotate({
    description: "The component to draw first.",
  }),
  title: Text120,
}).annotate({
  description:
    "One panel: components in a flat list that refer to each other by identifier.\n\n`E` and `F` name evidence and findings. A provider's document uses its own references; a bound\none uses Docket's identifiers (see [`crate::bind`]).",
  identifier: "SurfaceDocument",
});

export type Contract = {
  readonly greeting: Greeting;
  readonly host_message: HostMessage;
  readonly provider_event: ProviderEvent;
  readonly surface_document: SurfaceDocument;
} & { readonly [x: string]: Schema.Json };

export const Contract = Schema.StructWithRest(
  Schema.Struct({
    greeting: Greeting,
    host_message: HostMessage,
    provider_event: ProviderEvent,
    surface_document: SurfaceDocument,
  }),
  [Schema.Record(Schema.String, Schema.Json.annotate({ expected: "JSON value" }))],
).annotate({
  title: "Contract",
  description: "Everything that crosses the boundary, so that one document holds all definitions.",
});
