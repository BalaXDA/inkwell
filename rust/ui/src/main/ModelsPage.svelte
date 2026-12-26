<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { api } from '../lib/api';
  import { app } from '../lib/store.svelte';
  import { AI_STUDIO_URL, OLLAMA_URL } from '../lib/types';
  import type { AppSnapshot } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  let apiKey = $state('');
  let showKey = $state(false);
  let keyStatus = $state('');
  let keyError = $state('');
  let savingKey = $state(false);
  let removingKey = $state(false);

  let refreshingGemini = $state(false);
  let refreshingOllama = $state(false);

  let ollamaUrl = $state('');
  let urlInput = $state<HTMLInputElement | null>(null);

  const isMac = $derived(snapshot.platform === 'macos');
  const isOllama = $derived(snapshot.settings.provider === 'ollama');
  const storageName = $derived(snapshot.keyStorageName || (isMac ? 'Keychain' : 'Credential Manager'));
  const chosenModel = $derived(snapshot.settings.modelChoice);
  const modelOptions = $derived.by(() => {
    const list = [...snapshot.models];
    if (chosenModel && !list.includes(chosenModel)) list.unshift(chosenModel);
    return list;
  });
  const autoLabel = $derived(`Auto${snapshot.settings.autoModel ? ` (${snapshot.settings.autoModel})` : ''}`);
  const ollamaChoices = $derived.by(() => {
    const list = [...snapshot.ollamaModels];
    const current = snapshot.settings.ollamaModel;
    if (current && !list.includes(current)) list.unshift(current);
    return list;
  });
  const geminiReady = $derived(snapshot.hasKey);
  const ollamaReady = $derived(snapshot.settings.ollamaModel.trim() !== '');

  // Follow the saved address whenever it changes; edits in the field are kept
  // until the user saves or another state update replaces the saved value.
  $effect(() => {
    ollamaUrl = snapshot.settings.ollamaUrl;
  });

  async function chooseProvider(provider: 'gemini' | 'ollama') {
    if (snapshot.settings.provider === provider) return;
    keyError = '';
    await app.save((draft) => {
      draft.provider = provider;
    });
  }

  async function saveKey() {
    if (savingKey) return;
    const key = apiKey.trim();
    keyError = '';
    keyStatus = '';
    if (!key) {
      await removeKey();
      return;
    }
    savingKey = true;
    try {
      const next = await api.saveApiKey(key);
      app.apply(next);
      apiKey = '';
      showKey = false;
      keyStatus = `Saved to ${storageName}.`;
    } catch (error) {
      keyError = String(error);
    } finally {
      savingKey = false;
    }
  }

  async function removeKey() {
    if (removingKey || !snapshot.hasKey) {
      if (!snapshot.hasKey) keyError = 'No key is saved.';
      return;
    }
    removingKey = true;
    keyError = '';
    keyStatus = '';
    try {
      const next = await api.removeApiKey();
      app.apply(next);
      apiKey = '';
      keyStatus = 'Key removed.';
    } catch (error) {
      keyError = String(error);
    } finally {
      removingKey = false;
    }
  }

  async function refreshGemini() {
    if (refreshingGemini) return;
    refreshingGemini = true;
    keyError = '';
    try {
      const next = await api.refreshModels();
      app.apply(next);
    } catch (error) {
      keyError = String(error);
    } finally {
      refreshingGemini = false;
    }
  }

  async function chooseGeminiModel(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    await app.save((draft) => {
      draft.modelChoice = value;
    });
  }

  async function refreshOllama() {
    if (refreshingOllama) return;
    refreshingOllama = true;
    try {
      // Read the field directly so a blur that lands just before the click
      // can never send the previously saved address.
      const url = urlInput?.value ?? ollamaUrl;
      const next = await api.refreshOllamaModels(url);
      app.apply(next);
      ollamaUrl = next.settings.ollamaUrl;
    } catch (error) {
      app.toast(String(error));
    } finally {
      refreshingOllama = false;
    }
  }

  async function chooseOllamaModel(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    await app.save((draft) => {
      draft.ollamaModel = value;
    });
  }

  function openLink(url: string) {
    api.openExternal(url).catch((error) => app.toast(String(error)));
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">AI Models</h1>
        <p class="page-sub">
          Inkwell works with Google Gemini or a local Ollama model. Pick one — your text is sent
          only to the provider you choose.
        </p>
      </div>
    </div>

    <div class="provider-grid" role="radiogroup" aria-label="Model provider">
      <button
        class="provider-card"
        class:selected={!isOllama}
        role="radio"
        aria-checked={!isOllama}
        onclick={() => chooseProvider('gemini')}
      >
        <div class="provider-top">
          <span class="provider-ico"><Icon name="sparkles" size={18} /></span>
          <span class="provider-radio">
            {#if !isOllama}<span class="radio-dot"></span>{/if}
          </span>
        </div>
        <div class="provider-name">Google Gemini</div>
        <p class="provider-desc">
          Fast cloud models with a free API key. Works on any computer with internet.
        </p>
        <div class="provider-foot">
          <span class="badge" class:success={geminiReady} class:warning={!geminiReady}>
            <span class="dot" class:off={!geminiReady}></span>
            {geminiReady ? 'Configured' : 'Needs API key'}
          </span>
        </div>
      </button>

      <button
        class="provider-card"
        class:selected={isOllama}
        role="radio"
        aria-checked={isOllama}
        onclick={() => chooseProvider('ollama')}
      >
        <div class="provider-top">
          <span class="provider-ico"><Icon name="cpu" size={18} /></span>
          <span class="provider-radio">
            {#if isOllama}<span class="radio-dot"></span>{/if}
          </span>
        </div>
        <div class="provider-name">Ollama <span class="local-tag">On this computer</span></div>
        <p class="provider-desc">
          Runs open models locally. Your text never leaves this {isMac ? 'Mac' : 'PC'} and it works
          offline once a model is downloaded.
        </p>
        <div class="provider-foot">
          <span class="badge" class:success={ollamaReady} class:warning={!ollamaReady}>
            <span class="dot" class:off={!ollamaReady}></span>
            {ollamaReady ? 'Configured' : 'No model yet'}
          </span>
        </div>
      </button>
    </div>

    <!-- Gemini -->
    <section class="group" class:dimmed={isOllama}>
      <div class="group-head">
        <h2 class="section-label">Google Gemini</h2>
        {#if isOllama}
          <span class="group-note">Select Google Gemini above to use it</span>
        {/if}
      </div>
      <div class="card configure-card">
        <div class="config-head">
          <div class="setting-info">
            <span class="setting-title">
              <Icon name="key" size={15} /> API key
              {#if snapshot.hasKey}
                <span class="badge success"><span class="dot"></span> Saved</span>
              {/if}
            </span>
            <span class="setting-desc">
              Stored in {storageName} on this {isMac ? 'Mac' : 'PC'}. Inkwell never shows it again
              and never sends it anywhere except Google's API.
            </span>
          </div>
          <button class="link-btn" onclick={() => openLink(AI_STUDIO_URL)}>
            Get a key <Icon name="external" size={13} />
          </button>
        </div>

        <div class="key-row">
          <div class="key-field">
            <input
              class="input mono"
              class:has-eye={snapshot.hasKey}
              type={showKey ? 'text' : 'password'}
              placeholder={snapshot.hasKey
                ? 'A key is saved — paste a new one to replace it'
                : 'Paste your Gemini API key'}
              aria-label="Gemini API key"
              autocomplete="off"
              spellcheck="false"
              bind:value={apiKey}
              onkeydown={(event) => {
                if (event.key === 'Enter' && !event.isComposing) {
                  event.preventDefault();
                  void saveKey();
                }
              }}
            />
            <button
              class="icon-btn eye-btn"
              title={showKey ? 'Hide key' : 'Show key'}
              aria-label={showKey ? 'Hide key' : 'Show key'}
              onclick={() => (showKey = !showKey)}
            >
              <Icon name={showKey ? 'eye-off' : 'eye'} size={16} />
            </button>
          </div>
          <button
            class="btn"
            class:primary={apiKey.trim().length > 0}
            class:secondary={apiKey.trim().length === 0}
            onclick={saveKey}
            disabled={savingKey || removingKey || (!apiKey.trim() && !snapshot.hasKey)}
          >
            {#if savingKey || removingKey}<span class="spinner"></span>{/if}
            {apiKey.trim() ? 'Save Key' : 'Remove Key'}
          </button>
        </div>

        {#if keyStatus}
          <p class="ok-text inline-note"><Icon name="check" size={13} /> {keyStatus}</p>
        {/if}
        {#if keyError}
          <p class="error-text inline-note" role="alert"><Icon name="alert" size={13} /> {keyError}</p>
        {/if}
      </div>

      <div class="card configure-card">
        <div class="config-head">
          <div class="setting-info">
            <span class="setting-title">Model</span>
            <span class="setting-desc">
              Auto picks the newest Flash-Lite model for you. Choose a specific model if you prefer.
            </span>
          </div>
          <button class="btn secondary sm" onclick={refreshGemini} disabled={refreshingGemini}>
            {#if refreshingGemini}
              <span class="spinner"></span> Fetching…
            {:else}
              <Icon name="refresh" size={13} /> Refresh Models
            {/if}
          </button>
        </div>

        <select
          class="select"
          aria-label="Gemini model"
          value={chosenModel}
          onchange={chooseGeminiModel}
        >
          <option value="">{autoLabel}</option>
          {#each modelOptions as model (model)}
            <option value={model}>{model}</option>
          {/each}
        </select>

        {#if snapshot.modelStatus}
          <p class="hint inline-note">{snapshot.modelStatus}</p>
        {:else if !snapshot.hasKey}
          <p class="hint inline-note">Add your API key to load the available models.</p>
        {/if}
      </div>
    </section>

    <!-- Ollama -->
    <section class="group" class:dimmed={!isOllama}>
      <div class="group-head">
        <h2 class="section-label">Ollama</h2>
        {#if !isOllama}
          <span class="group-note">Select Ollama above to use it</span>
        {/if}
      </div>
      <div class="card configure-card">
        <div class="config-head">
          <div class="setting-info">
            <span class="setting-title">
              <Icon name="cpu" size={15} /> Local model
              {#if ollamaReady}
                <span class="badge success"><span class="dot"></span> {snapshot.settings.ollamaModel}</span>
              {/if}
            </span>
            <span class="setting-desc">
              Start Ollama on this computer, then refresh to see the models you have pulled.
            </span>
          </div>
          <button class="link-btn" onclick={() => openLink(OLLAMA_URL)}>
            Get Ollama <Icon name="external" size={13} />
          </button>
        </div>

        <div class="field">
          <label class="field-label" for="ollama-model">Model</label>
          {#if ollamaChoices.length > 0}
            <select
              id="ollama-model"
              class="select"
              value={snapshot.settings.ollamaModel}
              onchange={chooseOllamaModel}
            >
              {#if !snapshot.settings.ollamaModel}
                <option value="">Choose a model…</option>
              {/if}
              {#each ollamaChoices as model (model)}
                <option value={model}>{model}</option>
              {/each}
            </select>
          {:else}
            <div class="no-models">
              No local models yet. In a terminal run <code>ollama pull llama3.2</code>, then refresh.
            </div>
          {/if}
        </div>

        <div class="field">
          <label class="field-label" for="ollama-url">Ollama address</label>
          <div class="url-row">
            <input
              id="ollama-url"
              class="input mono"
              type="text"
              placeholder="http://localhost:11434"
              autocomplete="off"
              spellcheck="false"
              bind:this={urlInput}
              bind:value={ollamaUrl}
              onkeydown={(event) => {
                if (event.key === 'Enter' && !event.isComposing) {
                  event.preventDefault();
                  void refreshOllama();
                }
              }}
            />
            <button class="btn secondary" onclick={refreshOllama} disabled={refreshingOllama}>
              {#if refreshingOllama}
                <span class="spinner"></span> Checking…
              {:else}
                <Icon name="refresh" size={14} /> Save &amp; Refresh
              {/if}
            </button>
          </div>
          <span class="hint">Leave the default unless Ollama runs somewhere else.</span>
        </div>

        {#if snapshot.ollamaStatus}
          <p class="hint inline-note"><Icon name="info" size={13} /> {snapshot.ollamaStatus}</p>
        {/if}
      </div>
    </section>

    <div class="banner info">
      <Icon name="shield" size={15} />
      <span>
        Inkwell doesn't proxy your text. Selected text and prompts go straight from this app to
        {isOllama ? 'Ollama on this computer' : 'Google Gemini'}.
      </span>
    </div>
  </div>
</div>

<style>
  .provider-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .provider-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    text-align: left;
    padding: 16px 18px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    transition: border-color var(--speed) ease, background var(--speed) ease,
      box-shadow var(--speed) ease;
    min-width: 0;
  }

  .provider-card:hover {
    border-color: var(--border-strong);
    background: var(--surface-high);
  }

  .provider-card.selected {
    border-color: var(--primary);
    background:
      radial-gradient(120% 120% at 100% 0%, var(--primary-soft-strong) 0%, transparent 60%),
      var(--surface);
    box-shadow: 0 0 0 1px var(--primary);
  }

  .provider-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    margin-bottom: 4px;
  }

  .provider-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--primary-soft);
    color: var(--primary);
  }

  .provider-radio {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 999px;
    border: 1.5px solid var(--border-strong);
    flex-shrink: 0;
  }

  .provider-card.selected .provider-radio {
    border-color: var(--primary);
  }

  .radio-dot {
    width: 9px;
    height: 9px;
    border-radius: 999px;
    background: var(--primary);
  }

  .provider-name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-family: var(--font-display);
    font-size: 15.5px;
    font-weight: 650;
    color: var(--text);
    flex-wrap: wrap;
  }

  .local-tag {
    font-family: var(--font-ui);
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--primary);
    background: var(--primary-soft);
    padding: 2px 7px;
    border-radius: 999px;
  }

  .provider-desc {
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--text-variant);
    flex: 1 1 auto;
  }

  .provider-foot {
    margin-top: 8px;
  }

  .group-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .group-note {
    font-size: 12px;
    color: var(--text-faint);
  }

  .dimmed {
    opacity: 0.72;
    transition: opacity var(--speed) ease;
  }

  .dimmed:focus-within,
  .dimmed:hover {
    opacity: 1;
  }

  .configure-card {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
  }

  .config-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  .config-head .setting-title {
    gap: 7px;
  }

  .key-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .key-field {
    position: relative;
    flex: 1 1 260px;
    min-width: 200px;
    display: flex;
    align-items: center;
  }

  .key-field .input {
    padding-right: 38px;
  }

  .eye-btn {
    position: absolute;
    right: 3px;
    width: 28px;
    height: 28px;
  }

  .url-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .url-row .input {
    flex: 1 1 auto;
  }

  .inline-note {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .no-models {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px dashed var(--border-strong);
    background: var(--bg-low);
    font-size: 12.5px;
    color: var(--text-variant);
  }

  .no-models code {
    font-family: var(--font-mono);
    font-size: 12px;
    background: var(--surface-high);
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 1px 5px;
    color: var(--text);
  }

  @media (max-width: 760px) {
    .provider-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
