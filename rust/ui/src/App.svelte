<script lang="ts">
  import { onMount } from 'svelte';
  import { api, currentWindowLabel, onStateUpdate } from './lib/api';
  import { app } from './lib/store.svelte';
  import Main from './main/Main.svelte';
  import WelcomePage from './main/WelcomePage.svelte';
  import Panel from './panel/Panel.svelte';
  import Chat from './chat/Chat.svelte';

  const label = currentWindowLabel();
  const isChat = label.startsWith('chat-');
  const chatId = isChat ? label.slice(5) : '';
  const isPanel = !isChat && (label === 'panel' || location.hash.startsWith('#/panel'));

  let mounted = $state(isChat || isPanel);

  onMount(() => {
    document.documentElement.dataset.window = isChat ? 'chat' : isPanel ? 'panel' : 'main';
    if (!isChat && !isPanel) {
      void app.initMain().then(() => {
        mounted = true;
      });
      return;
    }
    // Panel and chat windows only need the shared state for the theme and
    // platform details; their content comes from their own snapshots.
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    media.addEventListener('change', (event) => {
      app.systemDark = event.matches;
    });
    void onStateUpdate((next) => app.apply(next));
    api
      .getState()
      .then((next) => app.apply(next))
      .catch(() => {});
  });

  // Keep the document theme in step with settings and the OS appearance.
  $effect(() => {
    const dark = app.isDark;
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  });

  // Welcome is its own full-window page, without the sidebar.
  const showWelcome = $derived(app.snapshot?.settings.welcomeDismissed === false && app.route === 'welcome');
</script>

{#if isChat}
  <Chat {chatId} />
{:else if isPanel}
  <Panel />
{:else if !mounted || !app.snapshot}
  <div class="boot" aria-label="Loading Inkwell">
    <div class="spinner"></div>
  </div>
{:else if showWelcome}
  <WelcomePage snapshot={app.snapshot} />
{:else}
  <Main snapshot={app.snapshot} />
{/if}

{#if app.toasts.length > 0 && !isPanel && !isChat}
  <div class="toast-host" aria-live="polite">
    {#each app.toasts as toast (toast.id)}
      <div class="toast">{toast.text}</div>
    {/each}
  </div>
{/if}

<style>
  .boot {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
  }
</style>
