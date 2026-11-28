<script lang="ts">
	/** `code` is trusted HTML from samples.ts. */
	let {
		title,
		code,
		terminal = true,
		class: className = ''
	}: { title: string; code: string; terminal?: boolean; class?: string } = $props();
</script>

<div
	class={[
		'flex flex-col overflow-hidden rounded-xl code-window',
		terminal ? 'bg-term' : 'bg-code',
		className
	]}
>
	<div
		class="flex h-10 shrink-0 items-center gap-2.5 border-b border-white/6 bg-linear-to-b from-white/5 to-transparent px-3"
	>
		<div class="flex gap-1.5" aria-hidden="true">
			<i class="size-2.5 rounded-full bg-white/12"></i>
			<i class="size-2.5 rounded-full bg-white/12"></i>
			<i class="size-2.5 rounded-full bg-white/12"></i>
		</div>
		<span
			class={[
				'truncate rounded-md px-2.5 py-1.5 font-mono text-xs/none font-medium',
				terminal ? 'bg-accent-hi/18 text-[#c4f2e2]' : 'bg-white/7 text-term-fg'
			]}
		>
			{title}
		</span>
	</div>
	<pre
		class="m-0 flex-1 overflow-x-auto px-5 pt-[18px] pb-5 font-mono text-[13px]/[1.7] text-term-fg tabular-nums">{@html code}</pre>
</div>
