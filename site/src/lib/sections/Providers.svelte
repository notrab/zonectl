<script lang="ts">
	import SectionHead from '../components/SectionHead.svelte';
	import { providers, writableProviders } from '../content';

	const words = [
		'Zero',
		'One',
		'Two',
		'Three',
		'Four',
		'Five',
		'Six',
		'Seven',
		'Eight',
		'Nine',
		'Ten',
		'Eleven',
		'Twelve'
	];
	const count = words[writableProviders] ?? String(writableProviders);
</script>

<div
	id="providers"
	class="relative isolate my-6 overflow-hidden bg-band py-24 text-[#f3f3f6] [color-scheme:dark]"
>
	<div
		aria-hidden="true"
		class="absolute inset-0 -z-10 bg-[radial-gradient(50%_60%_at_50%_0%,rgb(44_197_150/0.28),transparent_70%),radial-gradient(rgb(255_255_255/0.06)_1px,transparent_1.2px)] mask-[linear-gradient(#000_40%,transparent)] bg-size-[auto,18px_18px]"
	></div>
	<div class="mx-auto max-w-280 px-4">
		<div class="mb-10">
			<SectionHead
				center
				tone="band"
				icon="table"
				label="Providers"
				title="Wherever your domains ended up."
			>
				<p class="text-[#a4a5b3]">
					{count} DNS APIs supported for reading and writing, and read-only for every registrar that has
					no API.
				</p>
			</SectionHead>
		</div>

		<div
			class="overflow-x-auto rounded-2xl bg-white/3 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.08),inset_0_1px_0_rgb(255_255_255/0.06),0_30px_60px_-30px_rgb(44_197_150/0.45)] backdrop-blur-sm"
		>
			<table class="w-full min-w-[680px] border-collapse text-sm tabular-nums">
				<thead>
					<tr
						class="bg-white/3 font-mono text-xs/none font-medium tracking-[0.05em] text-[#8e8fa0] uppercase"
					>
						<th class="px-[18px] py-3.5 text-left font-medium">Provider</th>
						<th class="px-[18px] py-3.5 text-left font-medium">Support</th>
						<th class="px-[18px] py-3.5 text-left font-medium">Notes</th>
					</tr>
				</thead>
				<tbody>
					{#each providers as p (p.name)}
						<tr class="border-t border-white/7">
							<td class="px-[18px] py-3.5 whitespace-nowrap text-[#a4a5b3]">{p.name}</td>
							<td
								class={[
									'px-[18px] py-3.5 font-medium whitespace-nowrap',
									p.readOnly ? 'text-readonly' : 'text-term-add'
								]}
							>
								{p.readOnly ? 'read-only' : 'read and write'}
							</td>
							<td class="px-[18px] py-3.5 text-[#6f707d]">{p.notes}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<p class="mt-3.5 text-[13px] text-[#8e8fa0]">
			Run <code
				class="rounded-[5px] bg-white/8 px-[5px] py-px font-mono text-[0.86em] text-term-fg"
			>
				zonectl account providers
			</code> to see what each one needs.
		</p>
	</div>
</div>
