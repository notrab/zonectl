<script lang="ts">
	import Badge from '../components/Badge.svelte';
	import CodeWindow from '../components/CodeWindow.svelte';
	import Icon from '../components/Icon.svelte';
	import Points from '../components/Points.svelte';
	import SectionHead from '../components/SectionHead.svelte';
	import { keyPoints, keyStores } from '../content';
	import { configToml } from '../samples';
</script>

<section id="keys" class="pt-6 pb-22">
	<div
		class="mx-auto grid max-w-280 items-center gap-8 px-4 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)] lg:gap-14"
	>
		<div class="lg:order-2">
			<SectionHead icon="key" label="Keys" title="Client API keys never sit in a dotfile.">
				<p class="text-ink-2">
					The config file only says where each key lives. <code>zonectl account add</code> asks for the
					key without showing it and saves it to your system's keychain.
				</p>
				<Points items={keyPoints} />
			</SectionHead>
		</div>

		<div class="grid min-w-0 gap-4">
			<div class="overflow-hidden rounded-[14px] card">
				<div class="flex items-center gap-[11px] border-b border-line px-4 py-3.5">
					<span
						class="grid size-8 shrink-0 place-items-center rounded-[9px] bg-linear-to-b from-surface to-sunk text-ink-2 shadow-[0_0_0_1px_var(--line),0_1px_2px_rgb(19_19_22/0.06),var(--hl)]"
					>
						<Icon name="key" class="size-4" />
					</span>
					<div class="min-w-0">
						<strong class="block text-sm font-semibold tracking-[-0.01em]">Where keys live</strong>
						<small class="block truncate font-mono text-xs/[1.3] text-ink-3">
							~/.config/zonectl/config.toml
						</small>
					</div>
				</div>
				{#each keyStores as k (k.ref)}
					<div
						class="grid grid-cols-[30px_minmax(0,1fr)_auto] items-center gap-3 border-b border-line px-4 py-[11px] text-[13.5px]/[1.4] last:border-b-0"
					>
						<span
							class="grid size-[30px] place-items-center rounded-[9px] bg-add-bg text-add ring-1 ring-add/22 ring-inset"
						>
							<Icon name="check" class="size-3.5" strokeWidth={2} />
						</span>
						<span class="min-w-0">
							<b class="block truncate font-medium">{k.ref}</b>
							<small class="block truncate font-mono text-xs/[1.3] text-ink-3">{k.detail}</small>
						</span>
						<Badge tone={k.tone}>{k.tag}</Badge>
					</div>
				{/each}
			</div>
			<CodeWindow title="config.toml" code={configToml} terminal={false} />
		</div>
	</div>
</section>
