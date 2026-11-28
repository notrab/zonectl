<script lang="ts">
	import CopyButton from '../components/CopyButton.svelte';
	import Icon from '../components/Icon.svelte';
	import { install, providers } from '../content';
	import Showcase from './Showcase.svelte';
</script>

<header id="top" class="relative isolate pt-20 pb-6">
	<!-- dotted grid fading out from the headline -->
	<div
		aria-hidden="true"
		class="absolute inset-x-0 -top-16 bottom-0 -z-10 dots mask-[radial-gradient(ellipse_65%_55%_at_50%_25%,#000_25%,transparent_72%)]"
	></div>
	<!-- glow behind the showcase -->
	<div
		aria-hidden="true"
		class="absolute top-[260px] left-1/2 -z-10 h-[520px] w-[min(980px,100%)] -translate-x-1/2 bg-[radial-gradient(closest-side,var(--glow),transparent)] blur-[20px]"
	></div>

	<div class="mx-auto max-w-280 px-4">
		<div class="grid grid-cols-[minmax(0,1fr)] justify-items-center gap-6 text-center">
			<a
				href="#providers"
				class="inline-flex h-8 max-w-full items-center gap-2.5 rounded-full pr-3 pl-1 text-[13px] text-ink-2 raised"
			>
				<b
					class="inline-flex h-6 items-center rounded-full fill-accent px-[9px] text-xs/none font-semibold"
				>
					{providers.length}
				</b>
				<span class="truncate">bunny.net, Cloudflare, Route 53, Namecheap and more</span>
				<Icon name="chevron" class="size-3 shrink-0 text-ink-3" />
			</a>

			<h1 class="max-w-[19ch] text-[clamp(40px,6vw,66px)]/[0.98] font-semibold tracking-[-0.05em]">
				Your domains are everywhere. Your DNS doesn't have to be.
			</h1>

			<p class="max-w-[54ch] text-[clamp(17px,1.8vw,19px)] text-ink-2">
				Your own domains sit at one registrar, clients' at three others, and one is stuck somewhere
				with no API at all. zonectl gives you one command line for all of their DNS, without moving
				a thing.
			</p>

			<div class="flex max-w-full flex-wrap justify-center gap-2.5">
				<CopyButton command={install.brew} />
				<CopyButton command={install.cargo} variant="light" />
			</div>
		</div>

		<Showcase />
	</div>
</header>
