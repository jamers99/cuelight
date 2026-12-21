<script lang="ts">
  // A few line icons, so the screens don't lean on text symbols.
  type Name =
    | 'chevron'
    | 'x'
    | 'up'
    | 'down'
    | 'plus'
    | 'copy'
    | 'phone'
    | 'agent'
    | 'trash'
    | 'grip'
    | 'dot'
    | 'search'
    | 'undo'
    | 'redo';
  let { name, size = 16 }: { name: Name; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === 'chevron'}
    <path d="m6 9 6 6 6-6" />
  {:else if name === 'x'}
    <path d="M18 6 6 18M6 6l12 12" />
  {:else if name === 'up'}
    <path d="m18 15-6-6-6 6" />
  {:else if name === 'down'}
    <path d="m6 9 6 6 6-6" />
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" />
  {:else if name === 'copy'}
    <rect x="9" y="9" width="12" height="12" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" />
  {:else if name === 'phone'}
    <rect x="6" y="2" width="12" height="20" rx="2" /><path d="M11 18h2" />
  {:else if name === 'agent'}
    <rect x="4" y="7" width="16" height="13" rx="3" /><path d="M12 3v4M9 13h.01M15 13h.01" />
  {:else if name === 'trash'}
    <path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />
  {:else if name === 'grip'}
    <path d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01" />
  {:else if name === 'dot'}
    <circle cx="12" cy="12" r="5" fill="currentColor" stroke="none" />
  {:else if name === 'undo'}
    <path d="M9 14 4 9l5-5" /><path d="M4 9h11a5 5 0 0 1 0 10h-3" />
  {:else if name === 'redo'}
    <path d="m15 14 5-5-5-5" /><path d="M20 9H9a5 5 0 0 0 0 10h3" />
  {:else if name === 'search'}
    <circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" />
  {/if}
</svg>
