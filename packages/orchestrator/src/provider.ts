import type {
  FailureCategory,
  HostMessage,
  ProviderEvent,
  ProviderIdentity,
} from "@docket/contracts";
import { Context, Data } from "effect";
import type { Stream } from "effect";

/** What to analyse: the changed regions Docket chose to share. */
export type AnalyzeRequest = Extract<HostMessage, { readonly type: "analyze" }>;

type Body<Event> = Event extends ProviderEvent ? Pick<Event, "kind" | "payload"> : never;

/**
 * What a provider yields. The runner adds the envelope, the start and the end, so a provider
 * can't get those wrong.
 */
export type Proposal = Exclude<
  Body<ProviderEvent>,
  { readonly kind: "run.started" | "run.failed" | "run.cancelled" }
>;

/** Why a provider gave up. The message reaches the reviewer: no source text, no tokens. */
export class ProviderFailure extends Data.TaggedError("ProviderFailure")<{
  readonly category: FailureCategory;
  readonly message: string;
  /** Whether trying again could help. */
  readonly retryable: boolean;
}> {}

export interface AnalysisProviderShape {
  readonly identity: ProviderIdentity;
  /** Whether it sends what it is given to another machine. */
  readonly sendsCodeElsewhere: boolean;
  readonly analyze: (request: AnalyzeRequest) => Stream.Stream<Proposal, ProviderFailure>;
}

/** Produces an analysis. Each provider is a Layer. */
export class AnalysisProvider extends Context.Service<AnalysisProvider, AnalysisProviderShape>()(
  "@docket/orchestrator/AnalysisProvider",
) {}
