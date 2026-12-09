import { useSyncExternalStore } from "react";
import { en, type Messages } from "../i18n/en";
import { fr } from "../i18n/fr";
import { api } from "./ipc";

export type Language = "fr" | "en";

const STORAGE_KEY = "claakecode.language";
const MESSAGES: Record<Language, Messages> = { en, fr };
const listeners = new Set<() => void>();

let current: Language = readStoredLanguage() ?? "en";

function readStoredLanguage(): Language | null {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    return stored === "fr" || stored === "en" ? stored : null;
  } catch {
    return null;
  }
}

function apply(next: Language) {
  current = next;
  document.documentElement.lang = next;
  // Menus and error messages on the Rust side follow the same language.
  void api.setUiLanguage(next).catch(() => {});
  listeners.forEach((listener) => listener());
}

/**
 * Resolve the language before the first render. Without a saved choice it follows the
 * system language, asked from Rust: the WebView reports the app bundle's language
 * (English), not the user's.
 */
export async function bootstrapLanguage(): Promise<void> {
  const stored = readStoredLanguage();
  const system = stored ? null : await api.systemLanguage().catch(() => null);
  apply(stored ?? (system?.toLowerCase().startsWith("fr") ? "fr" : "en"));
  // Another window changed the language.
  window.addEventListener("storage", (event) => {
    if (event.key !== STORAGE_KEY) return;
    const next = readStoredLanguage();
    if (next && next !== current) apply(next);
  });
}

export function setLanguage(next: Language): void {
  if (next === current) return;
  try {
    window.localStorage.setItem(STORAGE_KEY, next);
  } catch {
    // localStorage can be unavailable; the choice then lasts until the app quits.
  }
  apply(next);
}

export function language(): Language {
  return current;
}

/** Messages in the current language, for code outside React components. */
export function messages(): Messages {
  return MESSAGES[current];
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Messages in the current language; the component re-renders when it changes. */
export function useT(): Messages {
  return useSyncExternalStore(subscribe, messages);
}

export function useLanguage(): Language {
  return useSyncExternalStore(subscribe, language);
}
