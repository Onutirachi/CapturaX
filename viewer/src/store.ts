// The browser's `localStorage`, read and written without failing: private browsing may refuse it,
// and then a choice lasts the page.

export function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function keep(key: string, value: string | null): void {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    // Refused: the choice lasts the page.
  }
}
