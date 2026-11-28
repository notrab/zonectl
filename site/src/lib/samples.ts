// Terminal and code samples, as trusted HTML. Template literals keep the
// column alignment that Svelte would otherwise collapse.
//
// Token classes (see layout.css): t-p prompt, t-o output, t-c comment,
// t-ok/t-add added, t-mod changed, t-del removed, t-k key, t-s string.

const $ = '<span class="t-p">$</span>';

export const showcase = {
	domains: `${$} zonectl domain list
<span class="t-o">DOMAIN          GROUP         ACCOUNT    PROVIDER</span>
acme.co.uk      client:acme   acme-nc    namecheap
acme.com        client:acme   acme-aws   route53
harbour.coffee  client:harb   harb-gd    godaddy
notrab.dev      personal      cf         cloudflare
side-project.io personal      porky      porkbun
quill.co        client:quill  quill-reg  <span class="t-mod">manual</span>

${$} zonectl groups
<span class="t-o">GROUP         DOMAINS</span>
client:acme   2
client:harb   1
client:quill  1
personal      2`,

	change: `${$} zonectl set acme.co.uk A @ 203.0.113.10 --ttl 300
<span class="t-o">acme.co.uk</span>
  <span class="t-mod">~ @ A ttl 300</span>
      <span class="t-del">- 198.51.100.9</span>
      <span class="t-add">+ 203.0.113.10</span>
      <span class="t-o">ttl 3600 -&gt; 300</span>
<span class="t-o">Apply 1 change to acme.co.uk? [y/N]</span> y
<span class="t-ok">✓</span> acme.co.uk updated

${$} zonectl add acme.com TXT @ "google-site-verification=7Hq…" --yes
${$} zonectl rm harbour.coffee CNAME old-shop --yes`,

	find: `<span class="t-c"># Moving off an old server. Who still points at it?</span>
${$} zonectl find 76.76.21.21 --group client
<span class="t-o">DOMAIN          NAME  TYPE  VALUE</span>
acme.co.uk      @     A     76.76.21.21
acme.com        shop  A     76.76.21.21
harbour.coffee  @     A     76.76.21.21
quill.co        www   A     76.76.21.21

${$} zonectl find mailgun --json | jq '.matches[].domain'`,

	git: `${$} zonectl export acme.co.uk &gt; zones/acme.co.uk.toml
${$} git commit -am "Move acme mail to Fastmail"

${$} zonectl apply acme.co.uk -f zones/acme.co.uk.toml --prune --dry-run
<span class="t-o">acme.co.uk</span>
  <span class="t-mod">~ @ MX</span>
      <span class="t-del">- 10 mx1.oldmail.net</span>
      <span class="t-add">+ 10 in1-smtp.messagingengine.com</span>
      <span class="t-add">+ 20 in2-smtp.messagingengine.com</span>
  <span class="t-mod">~ @ TXT</span>
      <span class="t-del">- v=spf1 include:oldmail.net -all</span>
      <span class="t-add">+ v=spf1 include:spf.messagingengine.com -all</span>`,

	live: `${$} zonectl lookup acme.co.uk MX
<span class="t-o">NAME        TYPE  TTL  DATA</span>
acme.co.uk  MX    300  10 in1-smtp.messagingengine.com.
acme.co.uk  MX    300  20 in2-smtp.messagingengine.com.

${$} zonectl records acme.co.uk --type MX
<span class="t-o">NAME  TYPE  TTL  VALUE</span>
@     MX    300  10 in1-smtp.messagingengine.com
@     MX    300  20 in2-smtp.messagingengine.com

<span class="t-c"># lookup asks public DNS. records asks the provider.</span>`
};

export const configToml = `<span class="t-k">[accounts.acme-nc]</span>
provider = <span class="t-s">"namecheap"</span>
options = { username = <span class="t-s">"acme"</span>, client_ip = <span class="t-s">"203.0.113.9"</span> }
secrets = { api_key = <span class="t-s">"op://Clients/Acme Namecheap/credential"</span> }

<span class="t-k">[domains."acme.co.uk"]</span>
account = <span class="t-s">"acme-nc"</span>
group = <span class="t-s">"client:acme"</span>`;

export const noApi = `${$} zonectl account add quill-reg --provider 123-reg
${$} zonectl domain add quill.co --account quill-reg \\
    --group client:quill

${$} zonectl set quill.co A @ 203.0.113.10
<span class="t-o">quill.co</span>
  <span class="t-mod">~ @ A</span>
      <span class="t-del">- 198.51.100.9</span>
      <span class="t-add">+ 203.0.113.10</span>
<span class="t-del">error:</span> <span class="t-o">quill.co uses a registrar without a DNS API;
make the change above in its dashboard, then run
this command again: it says "already matches" once
the change is live</span>

<span class="t-c"># ...after updating it in the 123-reg dashboard</span>
${$} zonectl set quill.co A @ 203.0.113.10
<span class="t-o">quill.co already matches; nothing to change</span>`;
