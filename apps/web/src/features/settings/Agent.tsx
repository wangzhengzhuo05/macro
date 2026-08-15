import { t } from '@app/lib/i18n';
import AnthropicIcon from '@core/component/AI/assets/anthropic.svg';
import OpenAiIcon from '@core/component/AI/assets/openai.svg';
import { McpSetupCards } from '@core/component/AI/component/McpSetupCards';
import {
  type CustomerAiProvider,
  type OpenAiCompatibleProvider,
  useProviderApiKeys,
} from '@core/component/AI/credentials/provider-api-keys';
import EyeIcon from '@phosphor/eye.svg';
import EyeSlashIcon from '@phosphor/eye-slash.svg';
import { Button } from '@ui';
import { createEffect, createSignal, Show } from 'solid-js';
import {
  IntegrationRow,
  SettingsCard,
  SettingsPage,
  SettingsSection,
} from './primitives';

type ProviderKeyRowProps = {
  provider: CustomerAiProvider;
  title: string;
  description: string;
  apiKey: () => string | undefined;
  setApiKey: (provider: CustomerAiProvider, value: string) => void;
};

function ProviderKeyRow(props: ProviderKeyRowProps) {
  const [draft, setDraft] = createSignal('');
  const [editing, setEditing] = createSignal(false);
  const [showKey, setShowKey] = createSignal(false);

  createEffect(() => {
    if (!editing()) setDraft(props.apiKey() ?? '');
  });

  const isChanged = () => draft().trim() !== (props.apiKey() ?? '');
  const Icon = props.provider === 'anthropic' ? AnthropicIcon : OpenAiIcon;

  const save = () => {
    props.setApiKey(props.provider, draft());
    setEditing(false);
  };

  const remove = () => {
    props.setApiKey(props.provider, '');
    setDraft('');
    setEditing(false);
  };

  return (
    <IntegrationRow
      icon={<Icon />}
      title={props.title}
      description={props.description}
      status={
        <Show when={props.apiKey()}>
          <span class="rounded-full bg-green-500/10 px-2 py-0.5 text-xxs text-green-600">
            {t('Connected')}
          </span>
        </Show>
      }
      class="@container"
    >
      <div class="flex max-w-80 items-center gap-1.5">
        <div class="relative min-w-0 flex-1">
          <input
            type={showKey() ? 'text' : 'password'}
            value={draft()}
            autocomplete="off"
            spellcheck={false}
            placeholder={t('Paste API key')}
            aria-label={`${props.title} ${t('API key')}`}
            onInput={(event) => {
              setEditing(true);
              setDraft(event.currentTarget.value);
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && draft().trim()) save();
            }}
            class="h-8 w-44 rounded-md border border-edge bg-surface-secondary px-2.5 pr-8 text-xs text-ink outline-none focus:border-accent @[560px]:w-56"
          />
          <button
            type="button"
            class="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-ink-extra-muted hover:text-ink"
            aria-label={t(showKey() ? 'Hide API key' : 'Show API key')}
            onClick={() => setShowKey((value) => !value)}
          >
            <Show when={showKey()} fallback={<EyeIcon class="size-3.5" />}>
              <EyeSlashIcon class="size-3.5" />
            </Show>
          </button>
        </div>
        <Show when={props.apiKey() && !isChanged()}>
          <Button variant="ghost" onClick={remove}>
            {t('Remove')}
          </Button>
        </Show>
        <Show when={isChanged()}>
          <Button variant="base" disabled={!draft().trim()} onClick={save}>
            {t('Save')}
          </Button>
        </Show>
      </div>
    </IntegrationRow>
  );
}

type OpenAiCompatibleRowProps = {
  value: () => OpenAiCompatibleProvider | undefined;
  setValue: (value: OpenAiCompatibleProvider | undefined) => void;
};

function OpenAiCompatibleRow(props: OpenAiCompatibleRowProps) {
  const [baseUrl, setBaseUrl] = createSignal('https://api.openai.com/v1');
  const [model, setModel] = createSignal('gpt-5.6');
  const [apiKey, setApiKey] = createSignal('');
  const [editing, setEditing] = createSignal(false);
  const [showKey, setShowKey] = createSignal(false);

  createEffect(() => {
    if (editing()) return;
    const value = props.value();
    setBaseUrl(value?.base_url ?? 'https://api.openai.com/v1');
    setModel(value?.model ?? 'gpt-5.6');
    setApiKey(value?.api_key ?? '');
  });

  const normalized = (): OpenAiCompatibleProvider => ({
    base_url: baseUrl().trim(),
    api_key: apiKey().trim(),
    model: model().trim(),
  });
  const isValid = () => {
    const value = normalized();
    if (!value.base_url || !value.api_key || !value.model) return false;
    try {
      return new URL(value.base_url).protocol === 'https:';
    } catch {
      return false;
    }
  };
  const isChanged = () => {
    const current = props.value();
    const next = normalized();
    return (
      next.base_url !== (current?.base_url ?? 'https://api.openai.com/v1') ||
      next.api_key !== (current?.api_key ?? '') ||
      next.model !== (current?.model ?? 'gpt-5.6')
    );
  };
  const edit = (setter: (value: string) => void, value: string) => {
    setEditing(true);
    setter(value);
  };
  const save = () => {
    if (!isValid()) return;
    props.setValue(normalized());
    setEditing(false);
  };
  const remove = () => {
    props.setValue(undefined);
    setApiKey('');
    setEditing(false);
  };
  const fieldClass =
    'h-8 min-w-0 rounded-md border border-edge bg-surface-secondary px-2.5 text-xs text-ink outline-none focus:border-accent';

  return (
    <IntegrationRow
      icon={<OpenAiIcon />}
      title="OpenAI-compatible"
      description="Any provider implementing OpenAI Chat Completions"
      status={
        <Show when={props.value()}>
          <span class="rounded-full bg-green-500/10 px-2 py-0.5 text-xxs text-green-600">
            {t('Connected')}
          </span>
        </Show>
      }
      class="@container"
    >
      <div class="grid w-full max-w-xl grid-cols-1 gap-1.5 @[560px]:grid-cols-2">
        <input
          class={fieldClass}
          value={baseUrl()}
          autocomplete="off"
          spellcheck={false}
          placeholder="https://provider.example/v1"
          aria-label="OpenAI-compatible Base URL"
          onInput={(event) => edit(setBaseUrl, event.currentTarget.value)}
        />
        <input
          class={fieldClass}
          value={model()}
          autocomplete="off"
          spellcheck={false}
          placeholder="Model ID"
          aria-label="OpenAI-compatible model ID"
          onInput={(event) => edit(setModel, event.currentTarget.value)}
        />
        <div class="relative min-w-0">
          <input
            type={showKey() ? 'text' : 'password'}
            class={`${fieldClass} w-full pr-8`}
            value={apiKey()}
            autocomplete="off"
            spellcheck={false}
            placeholder={t('Paste API key')}
            aria-label="OpenAI-compatible API key"
            onInput={(event) => edit(setApiKey, event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') save();
            }}
          />
          <button
            type="button"
            class="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-ink-extra-muted hover:text-ink"
            aria-label={t(showKey() ? 'Hide API key' : 'Show API key')}
            onClick={() => setShowKey((value) => !value)}
          >
            <Show when={showKey()} fallback={<EyeIcon class="size-3.5" />}>
              <EyeSlashIcon class="size-3.5" />
            </Show>
          </button>
        </div>
        <div class="flex items-center justify-end gap-1.5">
          <Show when={props.value() && !isChanged()}>
            <Button variant="ghost" onClick={remove}>
              {t('Remove')}
            </Button>
          </Show>
          <Show when={isChanged()}>
            <Button variant="base" disabled={!isValid()} onClick={save}>
              {t('Save')}
            </Button>
          </Show>
        </div>
      </div>
    </IntegrationRow>
  );
}

/** AI provider credentials and MCP setup. */
export function Agent() {
  const providerApiKeys = useProviderApiKeys();

  return (
    <SettingsPage
      title="AI Agent"
      description="Use your own provider key or connect other agents to your Macro workspace."
    >
      <SettingsSection
        title="Your API keys"
        description="Use AI Agent with your own provider account instead of a Macro membership."
      >
        <SettingsCard>
          <ProviderKeyRow
            provider="anthropic"
            title="Anthropic"
            description="Claude models"
            apiKey={() => providerApiKeys.keys().anthropic}
            setApiKey={providerApiKeys.setApiKey}
          />
          <ProviderKeyRow
            provider="openai"
            title="OpenAI"
            description="GPT models"
            apiKey={() => providerApiKeys.keys().openai}
            setApiKey={providerApiKeys.setApiKey}
          />
          <OpenAiCompatibleRow
            value={providerApiKeys.openAiCompatible}
            setValue={providerApiKeys.setOpenAiCompatible}
          />
        </SettingsCard>
        <p class="px-6 text-xs text-ink-extra-muted">
          {t(
            'Keys stay only in memory for this app session and are sent to Macro only when you use the matching provider. Compatible endpoints must use public HTTPS.'
          )}
        </p>
      </SettingsSection>

      <SettingsSection
        title="Macro MCP server"
        description="Connect other agents and tools to your Macro workspace."
      >
        <McpSetupCards class="max-w-none" />
      </SettingsSection>
    </SettingsPage>
  );
}
