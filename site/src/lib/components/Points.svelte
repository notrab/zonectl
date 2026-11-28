<script lang="ts">
	import Icon from './Icon.svelte';

	/** `body` is trusted HTML from content.ts so it can hold inline <code>. */
	let { items }: { items: { title: string; body: string }[] } = $props();
</script>

<ul class="mt-2 grid gap-3.5">
	{#each items as item (item.title)}
		<li class="grid grid-cols-[22px_minmax(0,1fr)] gap-3 text-[15px] text-ink-2">
			<span class="mt-px grid size-5 place-items-center rounded-md fill-accent">
				<Icon name="check" class="size-3" strokeWidth={2.2} />
			</span>
			<span><b class="font-semibold text-ink">{item.title}</b> {@html item.body}</span>
		</li>
	{/each}
</ul>
