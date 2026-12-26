<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import { api, onChatUpdate } from '../lib/api';
  import { renderMarkdown } from '../lib/markdown';
  import type { ChatSnapshot } from '../lib/types';

  interface Props {
    chatId: string;
  }

  let { chatId }: Props = $props();

  let snapshot = $state<ChatSnapshot | null>(null);
  let loadError = $state('');
  let input = $state('');
  let sendError = $state('');
  let copiedId = $state('');
  let textarea = $state<HTMLTextAreaElement | null>(null);
  let scroller = $state<HTMLDivElement | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;

  const messages = $derived(snapshot?.messages ?? []);
  const generating = $derived(snapshot?.isGenerating ?? false);

  function resizeInput() {
    const el = textarea;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(148, Math.max(24, el.scrollHeight))}px`;
  }

  function scrollToBottom() {
    const el = scroller;
    if (!el) return;
    requestAnimationFrame(() => {
      el.scrollTop = el.scrollHeight;
    });
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    (async () => {
      try {
        const initial = await api.chatGet(chatId);
        if (!disposed) snapshot = initial;
      } catch (error) {
        if (!disposed) loadError = String(error);
      }
      const off = await onChatUpdate((next) => {
        if (next.id === chatId) snapshot = next;
      });
      if (disposed) off();
      else unlisten = off;
      if (!disposed) {
        await tick();
        textarea?.focus();
      }
    })();

    return () => {
      disposed = true;
      unlisten?.();
      clearTimeout(copyTimer);
    };
  });

  // Follow new messages and streaming text.
  $effect(() => {
    void messages.length;
    const last = messages[messages.length - 1];
    if (last) {
      void last.text;
      void last.isStreaming;
      void last.error;
    }
    scrollToBottom();
  });

  // Keep the textarea height in step with its content.
  $effect(() => {
    void input;
    resizeInput();
  });

  async function send() {
    const text = input.trim();
    if (!text || generating || !snapshot) return;
    input = '';
    sendError = '';
    try {
      await api.chatSend(chatId, text);
    } catch (error) {
      sendError = String(error);
      input = text;
    }
    await tick();
    textarea?.focus();
  }

  async function stop() {
    try {
      await api.chatStop(chatId);
    } catch (error) {
      sendError = String(error);
    }
  }

  async function retry() {
    sendError = '';
    try {
      await api.chatRetry(chatId);
    } catch (error) {
      sendError = String(error);
    }
  }

  async function copy(messageId: string, text: string) {
    try {
      await api.copyText(text);
      copiedId = messageId;
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        if (copiedId === messageId) copiedId = '';
      }, 1500);
    } catch (error) {
      sendError = String(error);
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void send();
    }
  }
</script>

<div class="chat">
  {#if loadError}
    <div class="chat-empty">
      <div class="error-box"><Icon name="alert" size={16} /> {loadError}</div>
    </div>
  {:else if snapshot}
    <header class="chat-head">
      <div class="head-left">
        <Logo size={24} />
        <div class="head-titles">
          <h1>{snapshot.title}</h1>
          {#if snapshot.kind === 'summary'}
            <span class="kind">Summary</span>
          {:else if snapshot.kind === 'explain'}
            <span class="kind">Explanation</span>
          {/if}
        </div>
      </div>
      <span class="provider" title="Model in use">
        <span class="pdot"></span>
        {snapshot.providerLabel}
      </span>
    </header>

    <div class="chat-scroll" bind:this={scroller}>
      {#if messages.length === 0}
        <div class="chat-empty">
          <Logo size={44} />
          <h2>How can I help?</h2>
          <p>Ask anything. This conversation is forgotten when you close the window.</p>
        </div>
      {:else}
        <div class="messages">
          {#each messages as message, index (message.id)}
            {#if message.role === 'user'}
              <div class="row user">
                <div class="bubble user-bubble">{message.text}</div>
              </div>
            {:else}
              <div class="row assistant">
                <div class="avatar"><Logo size={22} /></div>
                <div class="assistant-body">
                  {#if message.text}
                    <div class="markdown reply">{@html renderMarkdown(message.text)}</div>
                  {/if}
                  {#if message.isStreaming}
                    {#if message.text}
                      <span class="caret">▍</span>
                    {:else}
                      <span class="typing" aria-label="Thinking"><i></i><i></i><i></i></span>
                    {/if}
                  {/if}
                  {#if message.error}
                    <div class="msg-error" role="alert">
                      <Icon name="alert" size={15} />
                      <span>{message.error}</span>
                    </div>
                  {/if}
                  {#if !message.isStreaming && !message.error && message.text}
                    <div class="msg-tools">
                      <button class="tool-btn" onclick={() => copy(message.id, message.text)}>
                        <Icon name={copiedId === message.id ? 'check' : 'copy'} size={13} />
                        {copiedId === message.id ? 'Copied' : 'Copy'}
                      </button>
                    </div>
                  {/if}
                  {#if message.error && index === messages.length - 1 && !generating}
                    <div class="msg-tools">
                      <button class="btn secondary sm" onclick={retry}>
                        <Icon name="refresh" size={13} /> Retry
                      </button>
                    </div>
                  {/if}
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>

    <footer class="composer-wrap">
      {#if sendError}
        <div class="send-error"><Icon name="alert" size={13} /> {sendError}</div>
      {/if}
      <div class="composer">
        <textarea
          bind:this={textarea}
          bind:value={input}
          rows="1"
          placeholder={snapshot.kind === 'chat' ? 'Ask anything…' : 'Ask a follow-up…'}
          aria-label="Message"
          onkeydown={onKeydown}
          disabled={generating}
        ></textarea>
        {#if generating}
          <button class="composer-btn stop" onclick={stop} title="Stop generating" aria-label="Stop generating">
            <Icon name="stop" size={14} />
          </button>
        {:else}
          <button
            class="composer-btn send"
            onclick={send}
            disabled={!input.trim()}
            title="Send"
            aria-label="Send"
          >
            <Icon name="arrow-up" size={16} stroke={2.2} />
          </button>
        {/if}
      </div>
      <p class="composer-hint">Enter to send · Shift+Enter for a new line</p>
    </footer>
  {/if}
</div>

<style>
  .chat {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--text);
  }

  .chat-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    flex-shrink: 0;
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .head-titles {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .head-titles h1 {
    font-family: var(--font-display);
    font-size: 14.5px;
    font-weight: 650;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .kind {
    font-size: 10.5px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--primary);
    background: var(--primary-soft);
    padding: 2px 7px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .provider {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--bg-low);
    font-size: 11.5px;
    font-weight: 550;
    color: var(--text-variant);
    max-width: 250px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex-shrink: 1;
    min-width: 0;
  }

  .pdot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--primary);
    flex-shrink: 0;
  }

  .chat-scroll {
    flex: 1 1 auto;
    overflow-y: auto;
    min-height: 0;
    padding: 18px 18px 8px;
  }

  .chat-empty {
    height: 100%;
    min-height: 260px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 10px;
    padding: 24px;
  }

  .chat-empty h2 {
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: 650;
    margin-top: 4px;
  }

  .chat-empty p {
    color: var(--text-variant);
    font-size: 13px;
    max-width: 300px;
    line-height: 1.55;
  }

  .messages {
    display: flex;
    flex-direction: column;
    gap: 18px;
    max-width: 680px;
    margin: 0 auto;
  }

  .row {
    display: flex;
    gap: 10px;
    animation: fade-in 160ms ease;
  }

  .row.user {
    justify-content: flex-end;
  }

  .bubble.user-bubble {
    max-width: 86%;
    background: var(--surface-high);
    border: 1px solid var(--border);
    border-radius: 13px 13px 4px 13px;
    padding: 9px 12px;
    font-size: 13.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }

  .row.assistant {
    align-items: flex-start;
  }

  .avatar {
    flex-shrink: 0;
    margin-top: 1px;
  }

  .assistant-body {
    flex: 1 1 auto;
    min-width: 0;
    padding-top: 1px;
  }

  .reply {
    color: var(--text);
  }

  .caret {
    color: var(--primary);
    font-size: 12px;
    animation: blink 1s steps(1) infinite;
  }

  .typing {
    display: inline-flex;
    gap: 4px;
    padding: 6px 0;
  }

  .typing i {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: var(--text-variant);
    animation: bounce 1.1s infinite ease-in-out;
  }

  .typing i:nth-child(2) {
    animation-delay: 0.15s;
  }

  .typing i:nth-child(3) {
    animation-delay: 0.3s;
  }

  .msg-error {
    display: inline-flex;
    align-items: flex-start;
    gap: 7px;
    margin-top: 4px;
    padding: 8px 10px;
    border-radius: 9px;
    background: var(--error-soft);
    color: var(--error);
    font-size: 12.5px;
    line-height: 1.45;
    max-width: 100%;
  }

  .msg-error span {
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .msg-error :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }

  .msg-tools {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 7px;
  }

  .tool-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 7px;
    margin-left: -7px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 550;
    color: var(--text-faint);
    transition: background var(--speed) ease, color var(--speed) ease;
  }

  .tool-btn:hover {
    background: var(--surface-high);
    color: var(--text);
  }

  .composer-wrap {
    flex-shrink: 0;
    padding: 10px 16px 12px;
    background: linear-gradient(to top, var(--bg) 70%, transparent);
  }

  .composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    max-width: 680px;
    margin: 0 auto;
    padding: 7px 7px 7px 13px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    transition: border-color var(--speed) ease, box-shadow var(--speed) ease;
  }

  .composer:focus-within {
    border-color: var(--primary);
    box-shadow: 0 0 0 3px var(--primary-soft);
  }

  .composer textarea {
    flex: 1 1 auto;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    resize: none;
    padding: 5px 0;
    font-size: 13.5px;
    line-height: 1.5;
    max-height: 148px;
  }

  .composer textarea::placeholder {
    color: var(--text-faint);
  }

  .composer-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    flex-shrink: 0;
    transition: background var(--speed) ease, opacity var(--speed) ease;
  }

  .composer-btn.send {
    background: var(--primary);
    color: var(--on-primary);
  }

  .composer-btn.send:hover:not(:disabled) {
    background: var(--primary-hover);
  }

  .composer-btn.send:disabled {
    opacity: 0.35;
  }

  .composer-btn.stop {
    background: var(--surface-highest);
    border: 1px solid var(--border-strong);
    color: var(--text);
  }

  .composer-btn.stop:hover {
    background: var(--surface-high);
  }

  .composer-hint {
    text-align: center;
    font-size: 11px;
    color: var(--text-faint);
    margin-top: 7px;
  }

  .send-error {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 680px;
    margin: 0 auto 8px;
    font-size: 12px;
    color: var(--error);
  }

  .error-box {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--error-soft);
    color: var(--error);
    font-size: 13px;
  }

  @keyframes blink {
    0%,
    45% {
      opacity: 1;
    }
    50%,
    95% {
      opacity: 0;
    }
    100% {
      opacity: 1;
    }
  }

  @keyframes bounce {
    0%,
    80%,
    100% {
      transform: translateY(0);
      opacity: 0.45;
    }
    40% {
      transform: translateY(-4px);
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .caret,
    .typing i {
      animation: none;
    }
  }
</style>
