import { beforeEach, describe, expect, test } from 'vitest';
import {
  APP_LOCALE_STORAGE_KEY,
  locale,
  normalizeLocale,
  setLocale,
  t,
} from './index';

describe('interface locale', () => {
  beforeEach(() => {
    localStorage.clear();
    setLocale('en-US');
  });

  test('normalizes Chinese browser locale variants', () => {
    expect(normalizeLocale('zh-CN')).toBe('zh-CN');
    expect(normalizeLocale('zh-Hans-SG')).toBe('zh-CN');
    expect(normalizeLocale('en-GB')).toBe('en-US');
  });

  test('persists and applies a locale immediately', () => {
    setLocale('zh-CN');

    expect(locale()).toBe('zh-CN');
    expect(t('Settings')).toBe('设置');
    expect(localStorage.getItem(APP_LOCALE_STORAGE_KEY)).toBe('zh-CN');
    expect(document.documentElement.lang).toBe('zh-CN');
  });

  test('falls back to English source copy when a translation is absent', () => {
    setLocale('zh-CN');
    expect(t('Macro')).toBe('Macro');
  });
});
