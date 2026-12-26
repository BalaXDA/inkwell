<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import ShortcutRecorder from '../components/ShortcutRecorder.svelte';
  import Toggle from '../components/Toggle.svelte';
  import { api } from '../lib/api';
  import { app } from '../lib/store.svelte';
  import type { AppInfo, AppSnapshot } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  type Appearance = 'system' | 'light' | 'dark';

  let shortcutError = $state('');
  let launchBusy = $state(false);
  let checkingAccess = $state(false);

  // Personal dictionary: edited locally, saved on blur so background state
  // updates never overwrite what is being typed.
  let dictionary = $state('');
  let dictionaryFocused = $state(false);

  // Add-app modal state for per-app tones.
  let addAppOpen = $state(false);
  let runningApps = $state<AppInfo[]>([]);
  let appsLoading = $state(false);
  let appsError = $state('');

  let confirmClearHistory = $state(false);

  const isMac = $derived(snapshot.platform === 'macos');

  $effect(() => {
    const saved = snapshot.settings.dictionaryText;
    if (!dictionaryFocused) dictionary = saved;
  });

  // Jump to the card requested by navigation (e.g. "Change shortcut").
  $effect(() => {
    const section = app.section;
    void snapshot.version;
    if (!section) return;
    tick().then(() => {
      requestAnimationFrame(() => {
        const el = document.getElementById(`settings-${section}`);
        el?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      });
    });
  });

  onMount(() => {
    // Accessibility permission can change in System Settings while Inkwell
    // is open; refresh quietly whenever the window regains focus.
    const onFocus = () => {
      if (!snapshot.accessibilitySupported) return;
      api
        .checkAccessibility(false)
        .then((next) => app.apply(next))
        .catch(() => {});
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  });

  async function setAppearance(appearance: Appearance) {
    if (snapshot.settings.appearance === appearance) return;
    await app.save((draft) => {
      draft.appearance = appearance;
    });
  }

  async function setMainShortcut(accelerator: string) {
    const outcome = await app.save((draft) => {
      if (accelerator) draft.hotkeys.main = accelerator;
    });
    if (outcome) {
      shortcutError = outcome.shortcutError || '';
      if (outcome.shortcutError) app.toast(outcome.shortcutError);
    }
  }

  async function setLaunch(enabled: boolean) {
    if (launchBusy) return;
    launchBusy = true;
    try {
      const next = await api.setLaunchAtLogin(enabled);
      app.apply(next);
    } catch (error) {
      app.toast(String(error));
    } finally {
      launchBusy = false;
    }
  }

  async function grantAccess() {
    if (checkingAccess) return;
    checkingAccess = true;
    try {
      const next = await api.checkAccessibility(true);
      app.apply(next);
      if (next.accessible) app.toast('Accessibility access granted.');
    } catch (error) {
      app.toast(String(error));
    } finally {
      checkingAccess = false;
    }
  }

  async function openAccessibilitySettings() {
    try {
      await api.openAccessibilitySettings();
    } catch (error) {
      app.toast(String(error));
    }
  }

  async function recheckAccess() {
    try {
      const next = await api.checkAccessibility(false);
      app.apply(next);
      app.toast(next.accessible ? 'Accessibility access granted.' : 'Still waiting for access.');
    } catch (error) {
      app.toast(String(error));
    }
  }

  async function setTranslationLanguage(language: string) {
    await app.save((draft) => {
      draft.translationLanguage = language;
    });
  }

  async function setKeepFormatting(enabled: boolean) {
    await app.save((draft) => {
      draft.keepFormatting = enabled;
    });
  }

  async function saveDictionary() {
    const value = dictionary;
    if (value === snapshot.settings.dictionaryText) return;
    await app.save((draft) => {
      draft.dictionaryText = value;
    });
  }

  async function saveTone(appId: string, value: string) {
    const tone = value.trim();
    const existing = snapshot.settings.appTones.find((item) => item.appId === appId);
    if (!existing || existing.tone === tone) return;
    await app.save((draft) => {
      const target = draft.appTones.find((item) => item.appId === appId);
      if (target) target.tone = tone;
    });
  }

  async function removeTone(appId: string) {
    await app.save((draft) => {
      draft.appTones = draft.appTones.filter((item) => item.appId !== appId);
    });
  }

  async function openAddApp() {
    addAppOpen = true;
    appsError = '';
    appsLoading = true;
    runningApps = [];
    try {
      runningApps = await api.runningApps();
    } catch (error) {
      appsError = String(error);
    } finally {
      appsLoading = false;
    }
  }

  async function addTone(appInfo: AppInfo) {
    addAppOpen = false;
    const outcome = await app.save((draft) => {
      if (draft.appTones.some((item) => item.appId === appInfo.appId)) return;
      draft.appTones.push({ appId: appInfo.appId, appName: appInfo.appName, tone: '' });
    });
    if (outcome) app.toast(`Added ${appInfo.appName}. Add a tone below.`);
  }

  const availableApps = $derived(
    runningApps.filter((item) => !snapshot.settings.appTones.some((tone) => tone.appId === item.appId)),
  );

  async function setHistory(enabled: boolean) {
    await app.save((draft) => {
      draft.historyEnabled = enabled;
    });
  }

  async function clearHistory() {
    try {
      const next = await api.clearHistory();
      app.apply(next);
      confirmClearHistory = false;
      app.toast('History cleared.');
    } catch (error) {
      app.toast(String(error));
    }
  }

  async function setAutoUpdate(enabled: boolean) {
    await app.save((draft) => {
      draft.autoUpdateCheck = enabled;
    });
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">Settings</h1>
        <p class="page-sub">
          Appearance, shortcuts, writing options and privacy. Model providers live under
          <button class="inline-link" onclick={() => app.navigate('models')}>AI Models</button>.
        </p>
      </div>
    </div>

    <!-- Appearance and startup -->
    <section class="group id-anchor" id="settings-appearance">
      <h2 class="section-label">Appearance &amp; startup</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Appearance</span>
            <span class="setting-desc">
              Follow your system setting, or keep Inkwell light or dark. Applies to every Inkwell
              window.
            </span>
          </div>
          <div class="setting-control">
            <div class="segmented" role="group" aria-label="Appearance">
              <button
                type="button"
                aria-pressed={snapshot.settings.appearance === 'system'}
                onclick={() => setAppearance('system')}
              >
                <Icon name="monitor" size={13} /> System
              </button>
              <button
                type="button"
                aria-pressed={snapshot.settings.appearance === 'light'}
                onclick={() => setAppearance('light')}
              >
                <Icon name="sun" size={13} /> Light
              </button>
              <button
                type="button"
                aria-pressed={snapshot.settings.appearance === 'dark'}
                onclick={() => setAppearance('dark')}
              >
                <Icon name="moon" size={13} /> Dark
              </button>
            </div>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Launch at login</span>
            <span class="setting-desc">
              Start Inkwell when you sign in to this {isMac ? 'Mac' : 'PC'} so your shortcuts are
              ready right away.
            </span>
          </div>
          <div class="setting-control">
            <Toggle
              checked={snapshot.settings.launchAtLogin}
              label="Launch at login"
              disabled={launchBusy}
              onchange={setLaunch}
            />
          </div>
        </div>
      </div>
    </section>

    <!-- Main shortcut -->
    <section class="group id-anchor" id="settings-shortcut">
      <h2 class="section-label">Global shortcut</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">
              Open Inkwell
              {#if snapshot.refusedShortcuts.includes('main')}
                <span class="badge warning"><Icon name="alert" size={12} /> Unavailable</span>
              {/if}
            </span>
            <span class="setting-desc">
              Opens Inkwell on selected text. With nothing selected, it opens a chat.
            </span>
          </div>
          <div class="setting-control">
            <ShortcutRecorder
              value={snapshot.settings.hotkeys.main}
              mac={isMac}
              onchange={setMainShortcut}
            />
          </div>
        </div>
        {#if shortcutError}
          <div class="setting-row message-row">
            <p class="error-text" role="alert"><Icon name="alert" size={13} /> {shortcutError}</p>
          </div>
        {:else if snapshot.refusedShortcuts.includes('main')}
          <div class="setting-row message-row">
            <p class="error-text">
              <Icon name="alert" size={13} /> Your system didn't accept this shortcut. Choose
              another one.
            </p>
          </div>
        {/if}
        <div class="setting-row link-row">
          <span class="setting-desc">
            Shortcuts for individual actions and custom commands are managed on the
            <button class="inline-link" onclick={() => app.navigate('actions')}>Actions</button> and
            <button class="inline-link" onclick={() => app.navigate('custom')}>
              Custom Commands
            </button> pages.
          </span>
        </div>
      </div>
    </section>

    <!-- Accessibility (macOS) -->
    {#if snapshot.accessibilitySupported}
      <section class="group id-anchor" id="settings-accessibility">
        <h2 class="section-label">Accessibility</h2>
        <div class="card-list">
          <div class="setting-row top">
            <div class="setting-info">
              <span class="setting-title">
                {#if snapshot.accessible}
                  <span class="badge success"><Icon name="check" size={12} /> Permission granted</span>
                {:else}
                  <span class="badge warning"><Icon name="alert" size={12} /> Permission needed</span>
                {/if}
              </span>
              <span class="setting-desc">
                Inkwell needs Accessibility access to read and replace your selected text.
              </span>
            </div>
            <div class="setting-control">
              {#if snapshot.accessible}
                <button class="btn secondary sm" onclick={recheckAccess}>
                  <Icon name="refresh" size={13} /> Check again
                </button>
              {:else}
                <button class="btn secondary sm" onclick={openAccessibilitySettings}>
                  Open System Settings
                </button>
                <button class="btn primary sm" onclick={grantAccess} disabled={checkingAccess}>
                  {#if checkingAccess}<span class="spinner"></span>{/if}
                  Grant Access…
                </button>
              {/if}
            </div>
          </div>
          {#if !snapshot.accessible}
            <div class="setting-row link-row">
              <span class="setting-desc">
                Turn on Inkwell in System Settings → Privacy &amp; Security → Accessibility, then
                come back here. Inkwell checks again automatically.
              </span>
            </div>
          {/if}
        </div>
      </section>
    {/if}

    <!-- Writing -->
    <section class="group id-anchor" id="settings-writing">
      <h2 class="section-label">Writing</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Translate to</span>
            <span class="setting-desc">
              The language used by the Translate action and the panel's Translate prompt.
            </span>
          </div>
          <div class="setting-control">
            <select
              class="select sm language-select"
              aria-label="Translate to"
              value={snapshot.settings.translationLanguage}
              onchange={(event) => setTranslationLanguage(event.currentTarget.value)}
            >
              {#each snapshot.translationLanguages as language (language)}
                <option value={language}>{language}</option>
              {/each}
            </select>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Keep bold, italics and links</span>
            <span class="setting-desc">
              When the app supports rich text, Inkwell keeps simple formatting such as bold,
              italics and links instead of pasting plain text.
            </span>
          </div>
          <div class="setting-control">
            <Toggle
              checked={snapshot.settings.keepFormatting}
              label="Keep bold, italics and links"
              onchange={setKeepFormatting}
            />
          </div>
        </div>

        <div class="setting-row top">
          <div class="setting-info grow">
            <label class="setting-title" for="settings-dictionary">Personal dictionary</label>
            <span class="setting-desc">
              Names and terms the model should spell exactly as written. Separate them with commas
              or new lines.
            </span>
            <textarea
              id="settings-dictionary"
              class="textarea dictionary"
              rows="3"
              placeholder="Names and terms, separated by commas"
              spellcheck="false"
              autocomplete="off"
              bind:value={dictionary}
              onfocus={() => (dictionaryFocused = true)}
              onblur={() => {
                dictionaryFocused = false;
                void saveDictionary();
              }}
            ></textarea>
          </div>
        </div>

        <div class="setting-row top">
          <div class="setting-info grow">
            <span class="setting-title">Tone per app</span>
            <span class="setting-desc">
              Give the model a tone hint for text selected in a particular app, for example “casual
              and brief” for chat or “formal” for email. Applies to every action in that app.
            </span>

            {#if snapshot.settings.appTones.length === 0}
              <div class="tones-empty">
                No app-specific tones yet. Add a running app to give it its own tone.
              </div>
            {:else}
              <div class="tone-list">
                {#each snapshot.settings.appTones as tone (tone.appId)}
                  <div class="tone-row">
                    <span class="tone-app" title={tone.appId}>
                      <span class="tone-ico"><Icon name="message-square" size={14} /></span>
                      <span class="tone-name">{tone.appName || tone.appId}</span>
                    </span>
                    <input
                      class="input tone-input"
                      type="text"
                      placeholder="e.g. casual and brief"
                      aria-label={`Tone for ${tone.appName || tone.appId}`}
                      value={tone.tone}
                      autocomplete="off"
                      onchange={(event) => saveTone(tone.appId, event.currentTarget.value)}
                    />
                    <button
                      class="icon-btn"
                      title="Remove tone"
                      aria-label={`Remove tone for ${tone.appName || tone.appId}`}
                      onclick={() => removeTone(tone.appId)}
                    >
                      <Icon name="trash" size={15} />
                    </button>
                  </div>
                {/each}
              </div>
            {/if}

            <div class="row mt-2">
              <button class="btn secondary sm" onclick={openAddApp}>
                <Icon name="plus" size={13} /> Add a Running App
              </button>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- History -->
    <section class="group id-anchor" id="settings-history">
      <h2 class="section-label">History</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Save recent results on this {isMac ? 'Mac' : 'PC'}</span>
            <span class="setting-desc">
              Keeps up to 50 of your latest results locally so you can copy them again. Nothing is
              uploaded or synced.
            </span>
          </div>
          <div class="setting-control">
            <Toggle
              checked={snapshot.settings.historyEnabled}
              label="Save recent results"
              onchange={setHistory}
            />
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Saved results</span>
            <span class="setting-desc">
              {#if snapshot.history.length === 0}
                Nothing saved yet.
              {:else}
                {snapshot.history.length} saved {snapshot.history.length === 1 ? 'result' : 'results'} on
                this {isMac ? 'Mac' : 'PC'}.
              {/if}
            </span>
          </div>
          <div class="setting-control">
            <button class="btn secondary sm" onclick={() => app.navigate('history')}>
              View history
            </button>
            <button
              class="btn danger sm"
              disabled={snapshot.history.length === 0}
              onclick={() => (confirmClearHistory = true)}
            >
              <Icon name="trash" size={13} /> Clear History
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- Updates and privacy -->
    <section class="group">
      <h2 class="section-label">Updates &amp; privacy</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Check automatically once a day</span>
            <span class="setting-desc">
              Inkwell asks GitHub for the latest version. Your text is never included. Manual
              checks are on the
              <button class="inline-link" onclick={() => app.navigate('about')}>About</button> page.
            </span>
          </div>
          <div class="setting-control">
            <Toggle
              checked={snapshot.settings.autoUpdateCheck}
              label="Check automatically once a day"
              onchange={setAutoUpdate}
            />
          </div>
        </div>
        <div class="setting-row top">
          <div class="setting-info grow">
            <span class="setting-title"><Icon name="shield" size={15} /> Your text stays yours</span>
            <span class="setting-desc privacy">
              No telemetry. Text goes to your chosen model only when you ask. The update check asks
              GitHub for the latest version and sends none of your text. Your API key is stored in
              {snapshot.keyStorageName || (isMac ? 'Keychain' : 'Credential Manager')}.
            </span>
          </div>
        </div>
      </div>
    </section>
  </div>
</div>

{#if addAppOpen}
  <Modal title="Add a running app" onclose={() => (addAppOpen = false)}>
    <p class="hint">Choose an app that's open right now. You can set its tone afterwards.</p>
    {#if appsLoading}
      <div class="apps-state"><span class="spinner"></span> Checking running apps…</div>
    {:else if appsError}
      <p class="error-text">{appsError}</p>
    {:else if availableApps.length === 0}
      <div class="apps-state">
        {runningApps.length === 0
          ? 'No other apps are open right now.'
          : 'Every open app already has a tone.'}
      </div>
    {:else}
      <div class="modal-list">
        {#each availableApps as item (item.appId)}
          <button onclick={() => addTone(item)}>
            <span class="app-ico"><Icon name="message-square" size={14} /></span>
            <span class="app-name">{item.appName}</span>
          </button>
        {/each}
      </div>
    {/if}
    {#snippet actions()}
      <button class="btn secondary" onclick={() => (addAppOpen = false)}>Done</button>
    {/snippet}
  </Modal>
{/if}

{#if confirmClearHistory}
  <Modal title="Clear all history?" onclose={() => (confirmClearHistory = false)}>
    <p class="hint">
      This permanently removes all {snapshot.history.length} saved
      {snapshot.history.length === 1 ? 'result' : 'results'} from this {isMac ? 'Mac' : 'PC'}. It
      can't be undone.
    </p>
    {#snippet actions()}
      <button class="btn secondary" onclick={() => (confirmClearHistory = false)}>Cancel</button>
      <button class="btn danger solid" onclick={clearHistory}>
        <Icon name="trash" size={14} /> Clear History
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .inline-link {
    color: var(--primary);
    font-weight: 550;
    display: inline;
  }

  .inline-link:hover {
    text-decoration: underline;
  }

  .language-select {
    min-width: 152px;
  }

  .message-row {
    padding-top: 10px;
    padding-bottom: 10px;
    background: var(--error-soft);
  }

  .message-row .error-text {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }

  .link-row {
    padding-top: 11px;
    padding-bottom: 11px;
    background: var(--bg-low);
  }

  .link-row .setting-desc {
    max-width: none;
  }

  .dictionary {
    margin-top: 8px;
    min-height: 76px;
    font-size: 13px;
  }

  .tones-empty {
    margin-top: 9px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    border: 1px dashed var(--border);
    background: var(--bg-low);
    font-size: 12.5px;
    color: var(--text-variant);
  }

  .tone-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin-top: 10px;
  }

  .tone-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .tone-app {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    width: 168px;
    flex-shrink: 0;
    min-width: 0;
  }

  .tone-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: var(--surface-high);
    color: var(--primary);
    flex-shrink: 0;
  }

  .tone-name {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tone-input {
    flex: 1 1 auto;
    min-width: 0;
    height: 32px;
    padding: 5px 10px;
    font-size: 12.5px;
  }

  .privacy {
    max-width: 640px;
  }

  .apps-state {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-low);
    border: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--text-variant);
  }

  .app-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--primary);
  }

  .app-name {
    font-weight: 550;
  }

  @media (max-width: 820px) {
    .setting-row {
      flex-wrap: wrap;
    }
    .tone-row {
      flex-wrap: wrap;
    }
    .tone-app {
      width: auto;
      flex: 1 1 100%;
    }
  }
</style>
