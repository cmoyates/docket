/** Property-based test iterations when `DOCKET_PROPERTY_RUNS` is unset. */
export const DEFAULT_PROPERTY_RUNS = 100;

/**
 * Number of iterations each property-based test should run.
 *
 * Fast local loops use the default; comprehensive runs raise it through
 * `DOCKET_PROPERTY_RUNS`. Invalid values fall back to the default rather than
 * silently disabling the test.
 */
export const propertyRuns = (environment: Readonly<Record<string, string | undefined>>): number => {
  const requested = Number(environment["DOCKET_PROPERTY_RUNS"]);
  return Number.isSafeInteger(requested) && requested > 0 ? requested : DEFAULT_PROPERTY_RUNS;
};
