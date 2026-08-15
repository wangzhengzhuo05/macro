import { useUserId } from '@core/context/user';
import { createEffect, createMemo, createSignal } from 'solid-js';

export type CustomerAiProvider = 'anthropic' | 'openai';

export type ProviderApiKeys = Partial<Record<CustomerAiProvider, string>>;

export type OpenAiCompatibleProvider = {
  base_url: string;
  api_key: string;
  model: string;
};

type CredentialState = {
  keys: ProviderApiKeys;
  openAiCompatible?: OpenAiCompatibleProvider;
  userId?: string;
};

const [credentialState, setCredentialState] = createSignal<CredentialState>({
  keys: {},
});

function loadUser(userId: string | undefined): void {
  if (credentialState().userId === userId) return;
  setCredentialState({
    userId,
    keys: {},
  });
}

/** Return the customer-key provider encoded in a `provider/model` id. */
export function customerAiProviderForModel(
  model: string
): CustomerAiProvider | undefined {
  const provider = model.split('/', 1)[0];
  return provider === 'anthropic' || provider === 'openai'
    ? provider
    : undefined;
}

/**
 * User-scoped, session-only provider API keys.
 *
 * Keys are retained only in memory and sent only with AI requests that target
 * the matching provider. They are never written to local storage, analytics,
 * or ordinary application data.
 */
export function useProviderApiKeys() {
  const userId = useUserId();

  createEffect(() => loadUser(userId()));

  const keys = createMemo<ProviderApiKeys>(() =>
    credentialState().userId === userId() ? credentialState().keys : {}
  );

  const setApiKey = (provider: CustomerAiProvider, value: string): void => {
    const currentUserId = userId();
    if (!currentUserId) return;
    loadUser(currentUserId);

    const next = { ...credentialState().keys };
    const normalized = value.trim();
    if (normalized) next[provider] = normalized;
    else delete next[provider];

    setCredentialState((current) => ({
      ...current,
      userId: currentUserId,
      keys: next,
    }));
  };

  const openAiCompatible = createMemo(() =>
    credentialState().userId === userId()
      ? credentialState().openAiCompatible
      : undefined
  );

  const setOpenAiCompatible = (
    value: OpenAiCompatibleProvider | undefined
  ): void => {
    const currentUserId = userId();
    if (!currentUserId) return;
    loadUser(currentUserId);
    const normalized = value
      ? {
          base_url: value.base_url.trim(),
          api_key: value.api_key.trim(),
          model: value.model.trim(),
        }
      : undefined;
    setCredentialState((current) => ({
      ...current,
      userId: currentUserId,
      openAiCompatible:
        normalized?.base_url && normalized.api_key && normalized.model
          ? normalized
          : undefined,
    }));
  };

  const apiKeyForModel = (model: string): string | undefined => {
    const provider = customerAiProviderForModel(model);
    return provider ? keys()[provider] : undefined;
  };

  return {
    keys,
    setApiKey,
    apiKeyForModel,
    hasApiKey: (provider: CustomerAiProvider) => !!keys()[provider],
    openAiCompatible,
    setOpenAiCompatible,
  };
}
