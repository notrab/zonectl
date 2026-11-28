// Copy and data for the landing page. Keep this in step with README.md and
// `zonectl account providers` in cli/src/providers/mod.rs.

export const repo = 'https://github.com/notrab/zonectl';

export const install = {
	brew: 'brew install notrab/tap/zonectl',
	cargo: 'cargo install zonectl'
};

export const nav = [
	{ href: '#why', label: 'Why' },
	{ href: '#groups', label: 'Groups' },
	{ href: '#keys', label: 'Keys' },
	{ href: '#no-api', label: 'No API?' },
	{ href: '#providers', label: 'Providers' }
];

export const pains = [
	{
		title: 'You could move yours',
		body: 'You probably should. Until then, your own domains are split across whichever registrar was cheapest the year you bought them.'
	},
	{
		title: "Clients' domains stay put",
		body: "They own the account, their IT person set it up, or there's email you daren't touch. You still have to change the records."
	},
	{
		title: 'Every dashboard is different',
		body: 'Each has its own login, two-factor prompt and record form, and its own idea of what <code>@</code> means. zonectl gives them all the same commands.'
	}
];

export const groupPoints = [
	{
		title: 'Import in one go.',
		body: '<code>zonectl domain import bunny</code> adds every domain an account can see.'
	},
	{
		title: 'One client, several registrars.',
		body: "Acme's .co.uk at Namecheap and .com on Route 53 still sit in one group."
	},
	{
		title: 'Search across them.',
		body: "<code>find</code> checks every domain in the group at once, and says which ones it couldn't reach."
	}
];

export const clientDomains = [
	{ domain: 'acme.co.uk', account: 'acme-nc', provider: 'Namecheap', group: 'client:acme' },
	{ domain: 'acme.com', account: 'acme-aws', provider: 'Route 53', group: 'client:acme' },
	{ domain: 'harbour.coffee', account: 'harb-gd', provider: 'GoDaddy', group: 'client:harb' },
	{
		domain: 'quill.co',
		account: 'quill-reg',
		provider: '123-reg · read-only',
		group: 'client:quill',
		readOnly: true
	}
];

export const keyPoints = [
	{
		title: 'Already in 1Password?',
		body: 'Point at it with <code>op://vault/item/field</code> and zonectl reads it through the 1Password CLI when it needs it.'
	},
	{
		title: 'Running in CI?',
		body: 'Use <code>env:NAME</code>, or set <code>ZONECTL_&lt;ACCOUNT&gt;_&lt;FIELD&gt;</code> to override any key.'
	},
	{
		title: 'Plain text is refused.',
		body: "Paste a raw key into the config and zonectl won't read it."
	}
];

export const keyStores = [
	{
		ref: 'keychain',
		detail: 'macOS Keychain · Windows Credential Manager · Linux Secret Service',
		tag: 'default',
		tone: 'off'
	},
	{
		ref: 'op://Clients/Acme Namecheap/credential',
		detail: 'read with the 1Password CLI',
		tag: '1Password',
		tone: 'accent'
	},
	{ ref: 'env:ACME_AWS_SECRET', detail: 'for CI and scripts', tag: 'env', tone: 'off' }
] as const;

export const noApiPoints = [
	{
		title: 'Same commands.',
		body: '<code>records</code>, <code>find</code> and <code>export</code> read what public DNS serves for the domain.'
	},
	{
		title: 'A checklist instead of a write.',
		body: '<code>set</code> and <code>apply</code> print exactly what to change in the dashboard.'
	},
	{
		title: "Know when it's done.",
		body: 'Run the same command again. It says <code>already matches</code> once the change is live.'
	}
];

export const providers = [
	{ name: 'bunny.net', notes: 'Pull zone and script records shown, not changed' },
	{ name: 'Cloudflare', notes: 'API token with Zone:DNS:Edit. Proxy setting kept on update' },
	{
		name: 'Route 53',
		notes: 'Public hosted zones. Alias and routing-policy records shown, not changed'
	},
	{ name: 'Namecheap', notes: 'Turn on API access and allowlist your IP' },
	{ name: 'GoDaddy', notes: 'Personal access token. A, AAAA, CNAME, MX, TXT and NS' },
	{ name: 'Porkbun', notes: 'Turn on API access per domain. 600 s minimum TTL' },
	{ name: 'IONOS', notes: 'Key from the IONOS developer portal' },
	{ name: 'DNSimple', notes: 'Account token, or a user token (plus account ID if it has several)' },
	{ name: 'Vercel', notes: 'Personal and team domains' },
	{ name: 'DigitalOcean', notes: 'Personal access token. 30 s minimum TTL' },
	{
		name: '123-reg, Fasthosts and anything else',
		notes: 'No DNS API, so zonectl reads public DNS and tells you what to change',
		readOnly: true
	}
];

export const writableProviders = providers.filter((p) => !p.readOnly).length;

export const steps = [
	install.brew,
	'zonectl account add bunny --provider bunny',
	'zonectl domain import bunny --group personal',
	'zonectl records yourdomain.com'
];
