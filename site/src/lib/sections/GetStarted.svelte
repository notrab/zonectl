<script lang="ts">
	import CopyButton from '../components/CopyButton.svelte';
	import { install, repo, steps } from '../content';
</script>

<div id="start" class="mx-auto max-w-280 px-4">
	<div
		class="relative isolate mt-14 mb-22 grid grid-cols-[minmax(0,1fr)] justify-items-center gap-5 overflow-hidden rounded-3xl px-6 py-18 text-center float"
	>
		<div
			aria-hidden="true"
			class="absolute inset-0 -z-10 bg-[radial-gradient(55%_90%_at_50%_100%,var(--glow),transparent_70%),radial-gradient(var(--dots)_1px,transparent_1.2px)] mask-[linear-gradient(transparent,#000_60%)] bg-size-[auto,18px_18px]"
		></div>
		<span class="text-[13px]/none font-medium text-accent">Get started</span>
		<h2 class="max-w-[16ch] text-[clamp(30px,4vw,44px)]/[1.06] font-semibold tracking-[-0.03em]">
			Every domain you look after, in one list by lunchtime.
		</h2>
		<ol class="grid w-full max-w-140 gap-2 text-left">
			{#each steps as step, i (step)}
				<li
					class="grid grid-cols-[24px_minmax(0,1fr)] items-center gap-3 rounded-[10px] px-3 py-2.5 font-mono text-[13px]/[1.4] raised"
				>
					<span
						class="grid size-6 place-items-center rounded-[7px] fill-accent font-sans text-[11px]/none font-semibold"
					>
						{i + 1}
					</span>
					<span class="[scrollbar-width:none] overflow-x-auto whitespace-nowrap">{step}</span>
				</li>
			{/each}
		</ol>
		<div class="flex max-w-full flex-wrap justify-center gap-2.5">
			<CopyButton command={install.brew} icon={false} />
			<a
				href={repo}
				class="inline-flex h-10 items-center rounded-[10px] px-4 text-sm font-medium whitespace-nowrap btn-light active:translate-y-px"
			>
				Read the README
			</a>
		</div>
	</div>
</div>
