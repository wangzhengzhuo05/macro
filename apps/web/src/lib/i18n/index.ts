import { createSignal } from 'solid-js';
import { zhCNMessages } from './messages';

export type AppLocale = 'en-US' | 'zh-CN';

export const APP_LOCALE_STORAGE_KEY = 'macro.app-locale';

export const supportedLocales: ReadonlyArray<{
  value: AppLocale;
  label: string;
}> = [
  { value: 'en-US', label: 'English' },
  { value: 'zh-CN', label: 'Chinese (Simplified)' },
];

/** Normalize browser and persisted locale values to an application locale. */
export function normalizeLocale(value: string | null | undefined): AppLocale {
  return value?.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US';
}

function readInitialLocale(): AppLocale {
  try {
    const persisted = globalThis.localStorage?.getItem(APP_LOCALE_STORAGE_KEY);
    if (persisted) return normalizeLocale(persisted);
  } catch {
    // Storage can be unavailable in privacy modes. Browser language remains a
    // safe, deterministic fallback.
  }
  return normalizeLocale(globalThis.navigator?.language);
}

const [locale, setLocaleSignal] = createSignal<AppLocale>(readInitialLocale());

function applyDocumentLocale(nextLocale: AppLocale) {
  globalThis.document?.documentElement.setAttribute('lang', nextLocale);
}

applyDocumentLocale(locale());

/** The currently selected interface language. */
export { locale };

/** Persist and immediately apply the selected interface language. */
export function setLocale(nextLocale: AppLocale) {
  setLocaleSignal(nextLocale);
  applyDocumentLocale(nextLocale);
  try {
    globalThis.localStorage?.setItem(APP_LOCALE_STORAGE_KEY, nextLocale);
  } catch {
    // Applying the in-memory preference is still useful when storage fails.
  }
}

/** Translate static application copy, falling back to the English source. */
export function t(source: string): string {
  if (locale() === 'en-US') return source;
  return zhCNMessages[source] ?? source;
}

/** Locale identifier suitable for Intl formatters. */
export function intlLocale(): AppLocale {
  return locale();
}
