/** The most characters that the protocol takes as prose. */
export const MAX_PROSE = 4000;

/**
 * Text from a model or a company as the protocol takes it: at most `limit` characters, with
 * ordinary line breaks. Docket refuses other control characters, and so they show as unknown.
 */
export const plainText = (text: string, limit: number): string => {
  const usable = text
    .replaceAll(/\r\n?/gu, "\n")
    .toWellFormed()
    .replaceAll(/(?![\n\t])\p{Cc}/gu, "\uFFFD")
    .trim();
  return Array.from(usable).slice(0, limit).join("").trim();
};
