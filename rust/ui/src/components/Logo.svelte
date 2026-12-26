<script lang="ts">
  interface Props {
    size?: number;
  }
  let { size = 28 }: Props = $props();
</script>

<div class="logo" style={`width:${size}px;height:${size}px`} aria-hidden="true">
  <svg width={size * 0.56} height={size * 0.56} viewBox="0 0 24 24" fill="none">
    <path d="M12 2L14.8 9.2L22 12L14.8 14.8L12 22L9.2 14.8L2 12L9.2 9.2L12 2Z" fill="currentColor" />
  </svg>
</div>

<style>
  .logo {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: 8px;
    background: linear-gradient(135deg, var(--primary) 0%, #6d28d9 100%);
    color: #111318;
  }
  :global([data-theme="light"]) .logo {
    color: #ffffff;
  }
</style>
