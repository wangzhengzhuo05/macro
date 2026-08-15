import { describe, expect, it } from 'vitest';
import { customerAiProviderForModel } from './provider-api-keys';

describe('customerAiProviderForModel', () => {
  it('recognizes providers supported by customer API keys', () => {
    expect(customerAiProviderForModel('anthropic/claude-opus-5')).toBe(
      'anthropic'
    );
    expect(customerAiProviderForModel('openai/gpt-5.6')).toBe('openai');
  });

  it('rejects malformed and unsupported provider ids', () => {
    expect(
      customerAiProviderForModel('customer/openai-compatible')
    ).toBeUndefined();
    expect(customerAiProviderForModel('custom/model')).toBeUndefined();
    expect(customerAiProviderForModel('gpt-5.6')).toBeUndefined();
    expect(customerAiProviderForModel('')).toBeUndefined();
  });
});
