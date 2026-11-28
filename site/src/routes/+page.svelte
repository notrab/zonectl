<script lang="ts">
	import Footer from '#lib/sections/Footer.svelte';
	import GetStarted from '#lib/sections/GetStarted.svelte';
	import Groups from '#lib/sections/Groups.svelte';
	import Hero from '#lib/sections/Hero.svelte';
	import Keys from '#lib/sections/Keys.svelte';
	import Nav from '#lib/sections/Nav.svelte';
	import NoApi from '#lib/sections/NoApi.svelte';
	import Providers from '#lib/sections/Providers.svelte';
	import Safe from '#lib/sections/Safe.svelte';
	import Why from '#lib/sections/Why.svelte';

	const title = 'zonectl: one CLI for DNS across every registrar';
	const description =
		"Your own domains and your clients' domains, wherever they're registered. List, change, search and diff DNS records across bunny.net, Cloudflare, Route 53, Namecheap, GoDaddy and more from one command line.";
</script>

<svelte:head>
	<title>{title}</title>
	<meta name="description" content={description} />
	<meta property="og:title" content={title} />
	<meta property="og:description" content={description} />
	<meta property="og:type" content="website" />
	<meta name="twitter:card" content="summary" />
	<meta name="theme-color" content="#f7f7f8" media="(prefers-color-scheme: light)" />
	<meta name="theme-color" content="#0b0b0e" media="(prefers-color-scheme: dark)" />
</svelte:head>

<Nav />
<main>
	<Hero />
	<Why />
	<Groups />
	<Keys />
	<NoApi />
	<Safe />
	<Providers />
	<GetStarted />
</main>
<Footer />
