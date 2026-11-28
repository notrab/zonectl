//! Command-line definitions. Each command's arguments are their own struct, so
//! `main` can hand a command to its module whole.

use crate::{providers, ui};
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

const HELP: &str = "\
\x1b[1;32m{name}\x1b[0m \x1b[2m{version}\x1b[0m
{about}

{usage-heading} {usage}

{all-args}{after-help}";

const AFTER_HELP: &str = "\
\x1b[1;32mExamples:\x1b[0m
  \x1b[1;36mzonectl account add bunny --provider bunny\x1b[0m     Save a bunny.net API key to your keychain
  \x1b[1;36mzonectl domain import bunny --group personal\x1b[0m   Track every domain the account can see
  \x1b[1;36mzonectl set acme.co.uk A @ 203.0.113.10\x1b[0m        Change a record, after showing the plan
  \x1b[1;36mzonectl find 76.76.21.21 --group client\x1b[0m        Find client domains pointing at an IP

Run \x1b[1;36mzonectl\x1b[0m on its own to see where you're up to.
Docs: https://github.com/notrab/zonectl";

#[derive(Parser)]
#[command(
    name = "zonectl",
    version,
    about = "One CLI for DNS across every registrar you use",
    styles = ui::STYLES,
    help_template = HELP,
    after_help = AFTER_HELP
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        env = "ZONECTL_CONFIG",
        hide_env_values = true,
        help = "Config file (default: ~/.config/zonectl/config.toml)"
    )]
    pub config: Option<PathBuf>,
    #[arg(long, global = true, help = "Print JSON instead of tables")]
    pub json: bool,
    #[arg(
        long,
        global = true,
        env = "ZONECTL_NO_INPUT",
        value_parser = clap::builder::BoolishValueParser::new(),
        help = "Never prompt; fail instead when something's missing (also off when not in a terminal or CI is set)"
    )]
    pub no_input: bool,
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Subcommand)]
pub enum Cmd {
    #[command(
        subcommand,
        about = "Connect provider logins",
        arg_required_else_help = true
    )]
    Account(AccountCmd),
    #[command(
        subcommand,
        about = "Track domains in groups",
        arg_required_else_help = true
    )]
    Domain(DomainCmd),
    #[command(about = "List groups and how many domains are in each")]
    Groups,
    #[command(about = "Show a domain's records")]
    Records(RecordsArgs),
    #[command(about = "Replace the values of one name+type")]
    Set(SetArgs),
    #[command(about = "Add a value to one name+type, keeping the others")]
    Add(AddArgs),
    #[command(about = "Remove one value, or the whole name+type")]
    Rm(RmArgs),
    #[command(about = "Make a domain match a TOML file of [[record]] entries")]
    Apply(ApplyArgs),
    #[command(about = "Print a domain as a TOML file `apply` accepts")]
    Export(ExportArgs),
    #[command(about = "Search records across every tracked domain")]
    Find(FindArgs),
    #[command(about = "Query public DNS (over HTTPS) to see what's live")]
    Lookup(LookupArgs),
}

#[derive(Args)]
pub struct RecordsArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
    #[arg(
        long = "type",
        short = 't',
        short_alias = 'r',
        value_name = "TYPE",
        help = "Only records of this type, e.g. MX"
    )]
    pub rtype: Option<String>,
    #[arg(long, short, help = "Only records at this name, e.g. www or @")]
    pub name: Option<String>,
}

#[derive(Args)]
pub struct SetArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
    #[arg(value_name = "TYPE", help = "Record type, e.g. A, CNAME, MX or TXT")]
    pub rtype: Option<String>,
    #[arg(help = "Name in the domain: @ for the domain itself, or e.g. www")]
    pub name: Option<String>,
    #[arg(help = "Every value the name+type should have")]
    pub values: Vec<String>,
    #[command(flatten)]
    pub w: WriteArgs,
}

#[derive(Args)]
pub struct AddArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
    #[arg(value_name = "TYPE", help = "Record type, e.g. A, CNAME, MX or TXT")]
    pub rtype: Option<String>,
    #[arg(help = "Name in the domain: @ for the domain itself, or e.g. www")]
    pub name: Option<String>,
    #[arg(help = "The value to add")]
    pub value: Option<String>,
    #[command(flatten)]
    pub w: WriteArgs,
}

#[derive(Args)]
pub struct RmArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
    #[arg(
        value_name = "TYPE",
        help = "Record type; leave it and NAME out to pick a record"
    )]
    pub rtype: Option<String>,
    #[arg(help = "Name in the domain: @ for the domain itself, or e.g. www")]
    pub name: Option<String>,
    #[arg(help = "Remove only this value; leave it out to remove them all")]
    pub value: Option<String>,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args)]
pub struct ApplyArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
    #[arg(long, short)]
    pub file: PathBuf,
    #[arg(
        long,
        help = "Delete records of the types in the file that the file doesn't list"
    )]
    pub prune: bool,
    #[arg(long, help = "Delete every record the file doesn't list")]
    pub prune_all: bool,
    #[arg(long)]
    pub dry_run: bool,
    #[arg(
        long,
        requires = "dry_run",
        help = "With --dry-run, exit 2 when the domain doesn't match the file"
    )]
    pub exit_code: bool,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args)]
pub struct ExportArgs {
    #[arg(help = "A tracked domain; leave it out to pick one")]
    pub domain: Option<String>,
}

#[derive(Args)]
pub struct FindArgs {
    #[arg(help = "Text to look for in names and values, e.g. an IP or hostname")]
    pub pattern: Option<String>,
    #[arg(long, short)]
    pub group: Option<String>,
}

#[derive(Args)]
pub struct LookupArgs {
    #[arg(help = "A full hostname, e.g. www.example.com")]
    pub name: Option<String>,
    #[arg(default_value = "A")]
    pub rtype: String,
}

#[derive(Args)]
pub struct WriteArgs {
    #[arg(long)]
    pub ttl: Option<u32>,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Subcommand)]
pub enum AccountCmd {
    #[command(
        about = "Add or update an account; prompts for keys and saves them to the OS keychain"
    )]
    Add(AccountAddArgs),
    #[command(about = "List connected accounts")]
    List,
    #[command(about = "Check an account's credentials by listing its domains")]
    Test {
        #[arg(help = "Account name; leave it out to pick one")]
        name: Option<String>,
    },
    #[command(about = "Disconnect an account and delete its keychain entries")]
    Remove {
        #[arg(help = "Account name; leave it out to pick one")]
        name: Option<String>,
        #[arg(long, help = "Don't ask for confirmation")]
        yes: bool,
    },
    #[command(about = "List supported providers and what each needs")]
    Providers,
}

#[derive(Args)]
pub struct AccountAddArgs {
    #[arg(
        help = "A name you choose for this login, e.g. bunny or acme-nc; leave it out to be walked through"
    )]
    pub name: Option<String>,
    #[arg(long, short, value_parser = providers::possible_values(), ignore_case = true, help = "Where this account's DNS lives")]
    pub provider: Option<String>,
    #[arg(long = "option", value_parser = kv, help = "Provider option, e.g. username=jamie")]
    pub options: Vec<(String, String)>,
    #[arg(long = "secret", value_parser = kv, help = "Read a key from op://vault/item/field or env:VAR instead of the keychain")]
    pub secrets: Vec<(String, String)>,
}

#[derive(Subcommand)]
pub enum DomainCmd {
    #[command(about = "Track one domain")]
    Add {
        #[arg(help = "The domain, e.g. example.com; leave it out to pick from the account")]
        domain: Option<String>,
        #[arg(long, short)]
        account: Option<String>,
        #[arg(long, short, help = "Group for the domain [default: personal]")]
        group: Option<String>,
        #[arg(long, help = "Don't check that the account can see the domain")]
        no_check: bool,
    },
    #[command(about = "Track every domain an account can see")]
    Import {
        #[arg(help = "Account name; leave it out to pick one")]
        account: Option<String>,
        #[arg(long, short, help = "Group for the domains [default: personal]")]
        group: Option<String>,
    },
    #[command(about = "List tracked domains")]
    List {
        #[arg(long, short)]
        group: Option<String>,
    },
    #[command(about = "Move domains to another group")]
    Move {
        #[arg(help = "Domains to move; leave them out to pick")]
        domains: Vec<String>,
        #[arg(long, short)]
        group: Option<String>,
    },
    #[command(about = "Stop tracking a domain (its DNS is untouched)")]
    Remove {
        #[arg(help = "A tracked domain; leave it out to pick one")]
        domain: Option<String>,
    },
}

fn kv(s: &str) -> Result<(String, String), String> {
    s.split_once('=')
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .ok_or_else(|| format!("expected key=value, got {s}"))
}
