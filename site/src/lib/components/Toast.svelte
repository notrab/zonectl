<script lang="ts">
	import { fade } from 'svelte/transition';
	import { toast } from '../toast.svelte';
</script>

<div aria-live="polite" class="contents">
	{#if toast.message}
		<div
			transition:fade={{ duration: 200 }}
			class="fixed bottom-[calc(24px+env(safe-area-inset-bottom,0px))] left-1/2 z-30 -translate-x-1/2 rounded-[10px] bg-(image:--btn-dark) px-3.5 py-2.5 text-[13px]/none font-medium text-(--btn-dark-fg) shadow-[0_0_0_1px_var(--btn-dark-ring),0_12px_30px_-10px_rgb(0_0_0/0.5)]"
		>
			{toast.message}
		</div>
	{/if}
</div>
