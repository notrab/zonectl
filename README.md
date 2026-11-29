[![zonectl: one command line for the DNS of every domain you look after](.github/cover.png)](https://zonectl.dev)

# zonectl

One CLI for the DNS of every domain you look after, wherever it's registered. Your own domains and client domains you can't move sit side by side, grouped so you can tell them apart.

**Website:** [zonectl.dev](https://zonectl.dev)

```sh
zonectl account add bunny --provider bunny            # prompts for the API key, saves it to the OS keychain
zonectl domain import bunny --group personal
zonectl domain add acme.co.uk --account acme-nc --group client:acme

zonectl records acme.co.uk
zonectl set acme.co.uk A @ 203.0.113.10 --ttl 300
zonectl add acme.co.uk TXT @ "google-site-verification=abc"
zonectl rm acme.co.uk CNAME old
zonectl find 76.76.21.21 --group client                # which client domains still point at the old host?
zonectl lookup www.acme.co.uk CNAME                    # what public DNS sees right now
```

Every write shows a plan first and asks before applying. Pass `--yes` in scripts. Add `--json` to any command for machine-readable output.

Leave out an argument and zonectl asks for it. `zonectl account add` on its own walks you through picking a provider, entering the key and choosing which of its domains to track. `zonectl records` and `zonectl set` let you pick the domain, type and name, checking values as you type, and `zonectl rm` offers the domain's existing records to choose from. Press Esc to cancel.

Prompts only appear when you're at a terminal. In scripts, pipes and CI (where `CI` is set), or with `--no-input` or `ZONECTL_NO_INPUT=1`, a missing argument is an error that says what to pass.

## Install

```sh
brew install notrab/tap/zonectl     # macOS and Linux
cargo install zonectl               # anywhere with Rust
```

Prebuilt binaries for macOS, Linux and Windows are on the [releases page](https://github.com/notrab/zonectl/releases).

## Providers

| Provider | Needs | Notes |
| --- | --- | --- |
| `bunny` | `api_key` | Pull zone, script and redirect records show as managed |
| `cloudflare` | `token` | Token with Zone:DNS:Edit. Updates keep the proxied flag |
| `porkbun` | `api_key`, `secret_key` | Turn on API access per domain. Minimum TTL 600 |
| `namecheap` | `api_key`, options `username`, `client_ip` | Allowlist your IP in the dashboard. Writes replace the whole host list, keeping records you didn't touch. URL redirects, like a new domain's parking page, can be removed with `zonectl rm` but not created |
| `godaddy` | `token` | Personal access token. A, AAAA, CNAME, MX, TXT, NS |
| `route53` | `access_key_id`, `secret_access_key` | Public zones. Alias and routing-policy records show as managed. `AWS_SESSION_TOKEN` is used if set |
| `ionos` | `api_key` | Written as `prefix.secret` |
| `dnsimple` | `token` | Account token. A user token with several accounts also needs `--option account_id=...` |
| `vercel` | `token` | Add `--option team_id=...` for team domains |
| `digitalocean` | `token` | Minimum TTL 30 |
| `manual` | nothing | Any registrar with no DNS API. `--provider 123-reg`, `fasthosts` and `other` all map here. Reads public DNS, and writes print the change for you to make in the dashboard |

### Registrars without an API

123-reg, Fasthosts and plenty of others have no DNS API, so zonectl can't write to them. It still tracks those domains alongside the rest:

```sh
zonectl account add client-reg --provider 123-reg
zonectl domain add quill.co --account client-reg --group client:quill
zonectl set quill.co A @ 203.0.113.10
# quill.co
#   ~ @ A
#       - 198.51.100.9
#       + 203.0.113.10
# error: quill.co uses a registrar without a DNS API; make the change above in its dashboard,
#        then run this command again: it says "already matches" once the change is live
```

`records`, `find` and `export` read what public DNS currently serves for the usual names, plus any name you ask about.

Run `zonectl account providers` for the same list.

## Groups

`domain add` checks that the account can see the domain, so a typo fails straight away. For a registrar with no API it checks that the domain exists in public DNS instead. Pass `--no-check` to skip this.

Every domain has a group, `personal` by default. Use `client:<name>` for client work. `--group client` matches every `client:*` group, so `zonectl domain list --group client` and `zonectl find <x> --group client` cover all of them.

```sh
zonectl groups
zonectl domain move acme.co.uk acme.com --group client:acme
```

## Secrets

Keys never go in the config file. Each one is a reference:

- `keychain`, the default. `account add` prompts with hidden input and saves to macOS Keychain, Windows Credential Manager or the Linux Secret Service, under the service `zonectl`.
- `op://vault/item/field`, read through the 1Password CLI (`op`) each time it's needed.
- `env:NAME`, read from an environment variable.

```sh
zonectl account add acme-nc --provider namecheap \
  --option username=acme --option client_ip=203.0.113.9 \
  --secret api_key=op://Clients/Acme Namecheap/credential
```

`ZONECTL_<ACCOUNT>_<FIELD>`, for example `ZONECTL_CF_TOKEN`, overrides any reference. That's handy in CI. A plain-text key in the config is refused.

`account remove` deletes the account's keychain entries too.

## Config

The config lives at `~/.config/zonectl/config.toml` on macOS and Linux (respecting `XDG_CONFIG_HOME`), or `%APPDATA%\zonectl` on Windows. Set `--config` or `ZONECTL_CONFIG` to use another file.

```toml
[accounts.bunny]
provider = "bunny"
secrets = { api_key = "keychain" }

[accounts.acme-nc]
provider = "namecheap"
options = { username = "acme", client_ip = "203.0.113.9" }
secrets = { api_key = "op://Clients/Acme Namecheap/credential" }

[domains."jamie.dev"]
account = "bunny"

[domains."acme.co.uk"]
account = "acme-nc"
group = "client:acme"
```

## Zone files

`export` prints a domain in the format `apply` reads, so you can keep client zones in git:

```sh
zonectl export acme.co.uk > acme.co.uk.toml
zonectl apply acme.co.uk -f acme.co.uk.toml --dry-run
zonectl apply acme.co.uk -f acme.co.uk.toml --prune
```

```toml
[[record]]
name = "@"
type = "MX"
ttl = 3600
values = ["10 mx1.mail.net.", "20 mx2.mail.net."]
```

Values use zone-file presentation: `10 host` for MX, `priority weight port target` for SRV, `0 issue "letsencrypt.org"` for CAA, and raw text for TXT. Long TXT values are split for you where the provider needs it. TTLs below a provider's minimum (600 on Porkbun and GoDaddy) are raised to it in the plan.

To catch drift in CI, add `--exit-code` to a dry run. It exits 2 when the live zone doesn't match the file:

```sh
zonectl apply acme.co.uk -f zones/acme.co.uk.toml --prune --dry-run --exit-code
```

`apply` changes only the name+type pairs the file lists. `--prune` also deletes records of those types that the file leaves out. `--prune-all` deletes everything the file leaves out. SOA, apex NS and provider-managed records are never touched.

## Repository layout

```
cli/    the zonectl crate (Rust)
site/   the zonectl website (SvelteKit and Tailwind, built as static files)
```

The root `Cargo.toml` is a Cargo workspace and the root `package.json` is a pnpm workspace, so both toolchains run from the repository root.

## Building

```sh
cargo build --release
cargo test
```

The tests drive the binary against local fake servers for bunny.net, Cloudflare, Namecheap, Route 53 and the manual provider. Every provider's base URL can be overridden with `ZONECTL_<PROVIDER>_URL`, and DNS-over-HTTPS with `ZONECTL_DOH_URL`.

## Website

```sh
pnpm install
pnpm dev       # http://localhost:5173
pnpm build     # static files in site/build
pnpm check     # svelte-check and TypeScript
```

The page copy lives in `site/src/lib/content.ts` and the terminal samples in `site/src/lib/samples.ts`. Keep the provider table there in step with the one above.

## Releasing

1. Bump `version` in `cli/Cargo.toml` and run `cargo check` so `Cargo.lock` follows, commit, then `git tag v0.2.0 && git push origin v0.2.0`.
2. The release workflow builds binaries for macOS, Linux and Windows and publishes them with `SHA256SUMS`.
3. `cargo publish -p zonectl`
4. `packaging/brew-formula.sh 0.2.0 > ../homebrew-tap/Formula/zonectl.rb`, then commit and push the tap (a clone of github.com/notrab/homebrew-tap next to this repo).
