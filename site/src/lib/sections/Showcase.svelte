<script lang="ts">
	import CodeWindow from '../components/CodeWindow.svelte';
	import Icon, { type IconName } from '../components/Icon.svelte';
	import { showcase } from '../samples';

	const tabs: { id: keyof typeof showcase; label: string; icon: IconName; title: string }[] = [
		{ id: 'domains', label: 'Every domain', icon: 'list', title: 'zonectl domain list' },
		{ id: 'change', label: 'Change a record', icon: 'pencil', title: 'zonectl set' },
		{ id: 'find', label: 'Search every client', icon: 'search', title: 'zonectl find' },
		{ id: 'git', label: 'Keep zones in git', icon: 'git', title: 'zonectl apply' },
		{ id: 'live', label: "Check it's live", icon: 'check', title: 'zonectl lookup' }
	];

	let active = $state(0);
	let buttons: HTMLButtonElement[] = $state([]);
	const tab = $derived(tabs[active]);

	function onkeydown(e: KeyboardEvent) {
		const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!step) return;
		e.preventDefault();
		active = (active + step + tabs.length) % tabs.length;
		buttons[active]?.focus();
	}
</script>

<div class="mt-14">
	<div
		role="tablist"
		aria-label="What zonectl does"
		tabindex="-1"
		class="mx-auto mb-4 flex w-fit max-w-full flex-wrap justify-center gap-1 rounded-xl bg-sunk p-1 inset-line"
		{onkeydown}
	>
		{#each tabs as t, i (t.id)}
			<button
				bind:this={buttons[i]}
				type="button"
				role="tab"
				id="tab-{t.id}"
				aria-controls="panel-{t.id}"
				aria-selected={active === i}
				tabindex={active === i ? 0 : -1}
				onclick={() => (active = i)}
				class={[
					'inline-flex h-[34px] cursor-pointer items-center gap-2 rounded-[9px] px-3.5 text-[13.5px]/none font-medium',
					active === i ? 'text-ink raised' : 'text-ink-2 hover:text-ink'
				]}
			>
				<Icon name={t.icon} class="size-[15px]" />
				{t.label}
			</button>
		{/each}
	</div>

	<div class="rounded-[22px] p-2.5 tray">
		<div
			class="overflow-hidden rounded-[14px] bg-linear-to-b from-sunk to-canvas p-[clamp(14px,3vw,32px)] shadow-[0_0_0_1px_var(--line)]"
		>
			{#key tab.id}
				<div
					role="tabpanel"
					id="panel-{tab.id}"
					aria-labelledby="tab-{tab.id}"
					class="motion-safe:animate-rise [&_pre]:min-h-[300px]"
				>
					<CodeWindow title={tab.title} code={showcase[tab.id]} />
				</div>
			{/key}
		</div>
	</div>
</div>
