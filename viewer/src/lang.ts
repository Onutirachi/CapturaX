// The page's language (FR-026, research R7): Portuguese or English from the browser's list, else
// English. The texts come from `/lang/<language>.json`; none is written in the scripts.

export type Language = "en" | "pt-BR";

/** The page's texts by key (the JSON files' content). */
export type Texts = Readonly<Record<string, string>>;

/**
 * The first language of the browser's list that the page has: any Portuguese is `pt-BR`, any
 * English `en`; a list with neither (or empty) gives `en`.
 */
export function pickLanguage(languages: readonly string[]): Language {
  for (const tag of languages) {
    const primary = tag.trim().toLowerCase().split(/[-_]/)[0];
    if (primary === "pt") {
      return "pt-BR";
    }
    if (primary === "en") {
      return "en";
    }
  }
  return "en";
}

/** The texts of `language`; empty when they cannot be loaded (each key then reads as itself). */
export async function loadTexts(
  language: Language,
  get: (url: string) => Promise<Response> = (url) => fetch(url),
): Promise<Texts> {
  try {
    const answer = await get(`/lang/${language}.json`);
    if (!answer.ok) {
      return {};
    }
    const texts: unknown = await answer.json();
    if (typeof texts !== "object" || texts === null || Array.isArray(texts)) {
      return {};
    }
    return Object.fromEntries(
      Object.entries(texts).filter((entry): entry is [string, string] => typeof entry[1] === "string"),
    );
  } catch {
    return {};
  }
}

/** The text of `key`, or the key itself when the file lacks it. */
export function text(texts: Texts, key: string): string {
  return Object.prototype.hasOwnProperty.call(texts, key) ? texts[key] : key;
}
