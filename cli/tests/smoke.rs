use serde_json::{Value, json};
use std::process::Command;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<(String, String, String)>>>;

fn serve(handler: impl Fn(&str, &str, &str) -> String + Send + 'static) -> (String, Log) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    let log: Log = Arc::default();
    let seen = log.clone();
    std::thread::spawn(move || {
        for mut req in server.incoming_requests() {
            let mut body = String::new();
            std::io::Read::read_to_string(req.as_reader(), &mut body).unwrap();
            let (method, path) = (req.method().to_string(), req.url().to_string());
            seen.lock()
                .unwrap()
                .push((method.clone(), path.clone(), body.clone()));
            let _ = req.respond(tiny_http::Response::from_string(handler(
                &method, &path, &body,
            )));
        }
    });
    (url, log)
}

fn zonectl(dir: &std::path::Path, env: &[(&str, &str)], args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_zonectl"))
        .args(args)
        .env("ZONECTL_CONFIG", dir.join("config.toml"))
        .env("NO_COLOR", "1")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr),
    )
}

fn setup(config: &str) -> tempdir::Dir {
    let dir = tempdir::Dir::new();
    std::fs::write(dir.0.join("config.toml"), config).unwrap();
    dir
}

mod tempdir {
    pub struct Dir(pub std::path::PathBuf);
    impl Dir {
        pub fn new() -> Self {
            let p = std::env::temp_dir().join(
                format!(
                    "zonectl-{}-{:?}",
                    std::process::id(),
                    std::thread::current().id()
                )
                .replace(['(', ')'], ""),
            );
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn cloudflare_set_add_rm_round_trip() {
    let records = Arc::new(Mutex::new(vec![
        json!({ "id": "r1", "type": "A", "name": "example.com", "content": "1.1.1.1", "ttl": 1 }),
        json!({ "id": "r2", "type": "TXT", "name": "example.com", "content": "\"v=spf1 -all\"", "ttl": 1 }),
    ]));
    let state = records.clone();
    let (url, log) = serve(move |method, path, body| {
        let mut recs = state.lock().unwrap();
        let ok = |result: Value| {
            json!({ "success": true, "result": result, "result_info": { "total_pages": 1 } })
                .to_string()
        };
        if path.starts_with("/zones?") {
            return ok(json!([{ "id": "z1", "name": "example.com" }]));
        }
        let id = path
            .split('/')
            .nth(4)
            .map(|s| s.split('?').next().unwrap().to_string());
        match (method, id) {
            ("GET", _) => ok(Value::Array(recs.clone())),
            ("POST", _) => {
                let mut r: Value = serde_json::from_str(body).unwrap();
                r["id"] = json!(format!("n{}", recs.len()));
                recs.push(r.clone());
                ok(r)
            }
            ("PATCH", Some(id)) => {
                let patch: Value = serde_json::from_str(body).unwrap();
                let r = recs.iter_mut().find(|r| r["id"] == id).unwrap();
                for (k, v) in patch.as_object().unwrap() {
                    r[k] = v.clone();
                }
                ok(r.clone())
            }
            ("DELETE", Some(id)) => {
                recs.retain(|r| r["id"] != id);
                ok(json!({ "id": id }))
            }
            _ => panic!("unexpected {method} {path}"),
        }
    });
    let dir = setup(
        "[accounts.cf]\nprovider = \"cloudflare\"\nsecrets = { token = \"keychain\" }\n\n[domains.\"example.com\"]\naccount = \"cf\"\ngroup = \"client:acme\"\n",
    );
    let env = [
        ("ZONECTL_CLOUDFLARE_URL", url.as_str()),
        ("ZONECTL_CF_TOKEN", "t0k"),
    ];

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["records", "example.com", "--name", "nope", "--type", "txt"],
    );
    assert!(
        ok && out.contains("No TXT records at nope.example.com.")
            && out.contains("zonectl lookup nope.example.com TXT")
            && !out.contains("NAME"),
        "{out}"
    );
    let (ok, out) = zonectl(&dir.0, &env, &["records", "example.com", "-t", "MX"]);
    assert!(
        ok && out.contains("example.com has no MX records."),
        "{out}"
    );
    let (_, out) = zonectl(
        &dir.0,
        &env,
        &["records", "example.com", "-n", "nope", "--json"],
    );
    assert_eq!(out.trim(), "[]");

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "set",
            "example.com",
            "A",
            "@",
            "2.2.2.2",
            "3.3.3.3",
            "--yes",
        ],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("~ @ A") && out.contains("- 1.1.1.1") && out.contains("+ 3.3.3.3"),
        "{out}"
    );

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "set",
            "example.com",
            "A",
            "example.com.",
            "3.3.3.3",
            "2.2.2.2",
            "--yes",
        ],
    );
    assert!(ok && out.contains("already matches"), "{out}");

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "add",
            "example.com",
            "MX",
            "@",
            "10 mx.example.net.",
            "--yes",
        ],
    );
    assert!(ok, "{out}");
    let (ok, out) = zonectl(&dir.0, &env, &["rm", "example.com", "TXT", "@", "--yes"]);
    assert!(ok, "{out}");

    let (ok, out) = zonectl(&dir.0, &env, &["records", "example.com", "--json"]);
    assert!(ok, "{out}");
    let sets: Value = serde_json::from_str(&out).unwrap();
    let summary: Vec<String> = sets
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            format!(
                "{} {} {}",
                s["name"].as_str().unwrap(),
                s["type"].as_str().unwrap(),
                s["values"]
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            "@ A [\"2.2.2.2\",\"3.3.3.3\"]",
            "@ MX [\"10 mx.example.net.\"]"
        ]
    );

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["set", "example.com", "CNAME", "@", "other.net"],
    );
    assert!(!ok && out.contains("apex"), "{out}");

    let (ok, out) = zonectl(
        &dir.0,
        &[("ZONECTL_CLOUDFLARE_URL", url.as_str())],
        &["set", "example.com", "A", "@", "9.9.9.9", "--yes"],
    );
    assert!(!ok && out.contains("keychain"), "{out}");

    assert!(
        log.lock()
            .unwrap()
            .iter()
            .all(|(_, p, _)| !p.contains("t0k"))
    );
    let (ok, out) = zonectl(&dir.0, &env, &["domain", "list", "--group", "client"]);
    assert!(
        ok && out.contains("example.com") && out.contains("client:acme"),
        "{out}"
    );

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["domain", "add", "typo.com", "--account", "cf"],
    );
    assert!(
        !ok && out.contains("cf can't see typo.com (it has example.com)"),
        "{out}"
    );
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["domain", "add", "typo.com", "--account", "cf", "--no-check"],
    );
    assert!(ok, "{out}");

    let exit = |values: &str| {
        let file = dir.0.join("check.toml");
        std::fs::write(
            &file,
            format!("[[record]]\nname = \"@\"\ntype = \"A\"\nvalues = {values}\n"),
        )
        .unwrap();
        Command::new(env!("CARGO_BIN_EXE_zonectl"))
            .args([
                "apply",
                "example.com",
                "-f",
                file.to_str().unwrap(),
                "--dry-run",
                "--exit-code",
            ])
            .env("ZONECTL_CONFIG", dir.0.join("config.toml"))
            .envs(env.iter().copied())
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(exit(r#"["2.2.2.2", "3.3.3.3"]"#), Some(0), "matching zone");
    assert_eq!(exit(r#"["9.9.9.9"]"#), Some(2), "drifted zone");
}

#[test]
fn bunny_set_add_rm_and_leaves_pull_zones_alone() {
    let records = Arc::new(Mutex::new(vec![
        json!({ "Id": 1, "Type": 0, "Name": "", "Value": "1.1.1.1", "Ttl": 300 }),
        json!({ "Id": 2, "Type": 7, "Name": "cdn", "Value": "", "Ttl": 300, "AcceleratedPullZoneId": 42 }),
    ]));
    let state = records.clone();
    let (url, log) = serve(move |method, path, body| {
        let mut recs = state.lock().unwrap();
        let path = path.split('?').next().unwrap();
        match (method, path) {
            ("GET", "/dnszone") => json!({
                "Items": [{ "Id": 7, "Domain": "example.com" }],
                "HasMoreItems": false
            })
            .to_string(),
            ("GET", "/dnszone/7") => json!({ "Id": 7, "Records": *recs }).to_string(),
            ("PUT", "/dnszone/7/records") => {
                let mut r: Value = serde_json::from_str(body).unwrap();
                r["Id"] = json!(recs.len() + 10);
                recs.push(r.clone());
                r.to_string()
            }
            (m, p) if p.starts_with("/dnszone/7/records/") => {
                let id: u64 = p.rsplit('/').next().unwrap().parse().unwrap();
                let at = recs.iter().position(|r| r["Id"] == id).unwrap();
                if m == "DELETE" {
                    recs.remove(at);
                } else {
                    let mut r: Value = serde_json::from_str(body).unwrap();
                    r["Id"] = json!(id);
                    recs[at] = r;
                }
                "{}".into()
            }
            _ => panic!("unexpected {method} {path}"),
        }
    });
    let dir = setup(
        "[accounts.bunny]\nprovider = \"bunny\"\nsecrets = { api_key = \"keychain\" }\n\n[domains.\"example.com\"]\naccount = \"bunny\"\n",
    );
    let env = [
        ("ZONECTL_BUNNY_URL", url.as_str()),
        ("ZONECTL_BUNNY_API_KEY", "k3y"),
    ];

    let (ok, out) = zonectl(&dir.0, &env, &["records", "example.com"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("1.1.1.1") && out.contains("pullzone:42"),
        "{out}"
    );
    assert!(out.contains("(managed)"), "{out}");

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["set", "example.com", "A", "@", "203.0.113.10", "--yes"],
    );
    assert!(ok, "{out}");
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["add", "example.com", "TXT", "_check", "hello", "--yes"],
    );
    assert!(ok, "{out}");
    {
        let recs = records.lock().unwrap();
        let a = recs.iter().find(|r| r["Type"] == 0).unwrap();
        assert_eq!(
            (&a["Id"], &a["Value"], &a["Name"]),
            (&json!(1), &json!("203.0.113.10"), &json!(""))
        );
        let txt = recs.iter().find(|r| r["Type"] == 3).unwrap();
        assert_eq!(
            (&txt["Name"], &txt["Value"]),
            (&json!("_check"), &json!("hello"))
        );
    }

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["rm", "example.com", "PULLZONE", "cdn", "--yes"],
    );
    assert!(!ok && out.contains("managed by the provider"), "{out}");
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["rm", "example.com", "TXT", "_check", "--yes"],
    );
    assert!(ok, "{out}");

    let recs = records.lock().unwrap();
    assert_eq!(recs.len(), 2, "{recs:?}");
    assert!(recs.iter().any(|r| r["AcceleratedPullZoneId"] == 42));
    let log = log.lock().unwrap();
    assert!(
        !log.iter()
            .any(|(m, p, _)| m != "GET" && p.ends_with("/records/2")),
        "the pull zone record was touched: {log:?}"
    );
}

#[test]
fn namecheap_set_hosts_keeps_untouched_records() {
    let (url, log) = serve(|_, _, body| {
        if body.contains("getHosts") {
            r#"<ApiResponse Status="OK"><CommandResponse><DomainDNSGetHostsResult Domain="example.co.uk" EmailType="MX">
<host HostId="1" Name="@" Type="A" Address="1.1.1.1" MXPref="10" TTL="1800" />
<host HostId="2" Name="@" Type="MX" Address="mx1.mail.net." MXPref="10" TTL="1800" />
<host HostId="3" Name="www" Type="CNAME" Address="example.co.uk." MXPref="10" TTL="1800" />
</DomainDNSGetHostsResult></CommandResponse></ApiResponse>"#
                .into()
        } else {
            r#"<ApiResponse Status="OK"><CommandResponse><DomainDNSSetHostsResult IsSuccess="true" /></CommandResponse></ApiResponse>"#.into()
        }
    });
    let dir = setup(
        "[accounts.nc]\nprovider = \"namecheap\"\noptions = { username = \"jamie\", client_ip = \"203.0.113.9\" }\n\n[domains.\"example.co.uk\"]\naccount = \"nc\"\n",
    );
    let env = [
        ("ZONECTL_NAMECHEAP_URL", url.as_str()),
        ("ZONECTL_NC_API_KEY", "k"),
    ];
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "set",
            "example.co.uk",
            "A",
            "@",
            "2.2.2.2",
            "--ttl",
            "300",
            "--yes",
        ],
    );
    assert!(ok, "{out}");
    let log = log.lock().unwrap();
    let set = &log
        .iter()
        .find(|(_, _, b)| b.contains("setHosts"))
        .unwrap()
        .2;
    for want in [
        "SLD=example",
        "TLD=co.uk",
        "Address1=mx1.mail.net.",
        "MXPref1=10",
        "HostName2=www",
        "RecordType3=A",
        "Address3=2.2.2.2",
        "TTL3=300",
        "EmailType=MX",
    ] {
        assert!(set.contains(want), "{want} missing from {set}");
    }
    assert!(!set.contains("1.1.1.1"));
}

#[test]
fn namecheap_rm_deletes_a_parking_redirect() {
    let (url, log) = serve(|_, _, body| {
        if body.contains("getHosts") {
            r#"<ApiResponse Status="OK"><CommandResponse><DomainDNSGetHostsResult Domain="example.dev" EmailType="NONE">
<host HostId="1" Name="@" Type="URL" Address="http://www.example.dev/" MXPref="10" TTL="1800" />
<host HostId="2" Name="www" Type="CNAME" Address="parkingpage.namecheap.com." MXPref="10" TTL="1800" />
</DomainDNSGetHostsResult></CommandResponse></ApiResponse>"#
                .into()
        } else {
            r#"<ApiResponse Status="OK"><CommandResponse><DomainDNSSetHostsResult IsSuccess="true" /></CommandResponse></ApiResponse>"#.into()
        }
    });
    let dir = setup(
        "[accounts.nc]\nprovider = \"namecheap\"\noptions = { username = \"jamie\", client_ip = \"203.0.113.9\" }\n\n[domains.\"example.dev\"]\naccount = \"nc\"\n",
    );
    let env = [
        ("ZONECTL_NAMECHEAP_URL", url.as_str()),
        ("ZONECTL_NC_API_KEY", "k"),
    ];

    // Shown, and left out of exports, but not changeable.
    let (ok, out) = zonectl(&dir.0, &env, &["records", "example.dev"]);
    assert!(ok && out.contains("(remove only)"), "{out}");
    let (ok, out) = zonectl(&dir.0, &env, &["export", "example.dev"]);
    assert!(ok && !out.contains("URL"), "{out}");
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["set", "example.dev", "URL", "@", "http://x.dev/", "--yes"],
    );
    assert!(!ok, "{out}");

    let (ok, out) = zonectl(&dir.0, &env, &["rm", "example.dev", "URL", "@", "--yes"]);
    assert!(ok, "{out}");
    let log = log.lock().unwrap();
    let set = &log
        .iter()
        .find(|(_, _, b)| b.contains("setHosts"))
        .unwrap()
        .2;
    assert!(set.contains("HostName1=www"), "{set}");
    assert!(!set.contains("URL") && !set.contains("HostName2"), "{set}");
}

#[test]
fn route53_lists_and_upserts_rrsets() {
    let (url, log_handle) = serve(|method, path, _| {
        if path.starts_with("/2013-04-01/hostedzone/Z1/rrset") && method == "GET" {
            r#"<ListResourceRecordSetsResponse><ResourceRecordSets>
<ResourceRecordSet><Name>example.com.</Name><Type>NS</Type><TTL>172800</TTL><ResourceRecords><ResourceRecord><Value>ns-1.awsdns-00.com.</Value></ResourceRecord></ResourceRecords></ResourceRecordSet>
<ResourceRecordSet><Name>example.com.</Name><Type>TXT</Type><TTL>300</TTL><ResourceRecords><ResourceRecord><Value>"v=spf1 " "-all"</Value></ResourceRecord></ResourceRecords></ResourceRecordSet>
<ResourceRecordSet><Name>\052.example.com.</Name><Type>A</Type><AliasTarget><DNSName>d1.cloudfront.net.</DNSName></AliasTarget></ResourceRecordSet>
</ResourceRecordSets><IsTruncated>false</IsTruncated></ListResourceRecordSetsResponse>"#
                .into()
        } else if path.starts_with("/2013-04-01/hostedzone") && method == "GET" {
            r#"<ListHostedZonesResponse><HostedZones><HostedZone><Id>/hostedzone/Z1</Id><Name>example.com.</Name><Config><PrivateZone>false</PrivateZone></Config></HostedZone></HostedZones><IsTruncated>false</IsTruncated></ListHostedZonesResponse>"#.into()
        } else {
            "<ChangeResourceRecordSetsResponse/>".into()
        }
    });
    let dir = setup(
        "[accounts.aws]\nprovider = \"route53\"\nsecrets = { access_key_id = \"env:AK\", secret_access_key = \"env:SK\" }\n\n[domains.\"example.com\"]\naccount = \"aws\"\n",
    );
    let env = [
        ("ZONECTL_ROUTE53_URL", url.as_str()),
        ("AK", "AKID"),
        ("SK", "secret"),
    ];
    let (ok, out) = zonectl(&dir.0, &env, &["records", "example.com"]);
    assert!(
        ok && out.contains("v=spf1 -all") && out.contains("* ") && out.contains("(managed)"),
        "{out}"
    );

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["set", "example.com", "A", "*", "1.2.3.4", "--yes"],
    );
    assert!(!ok && out.contains("managed by the provider"), "{out}");

    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "add",
            "example.com",
            "TXT",
            "@",
            "google-site-verification=abc",
            "--yes",
        ],
    );
    assert!(ok, "{out}");
    let log = log_handle.lock().unwrap();
    let (_, _, body) = log.iter().find(|(m, _, _)| m == "POST").unwrap();
    assert!(
        body.contains("<Action>UPSERT</Action>")
            && body.contains("<Value>\"v=spf1 -all\"</Value>")
            && body.contains("\"google-site-verification=abc\""),
        "{body}"
    );
    drop(log);

    let (ok, out) = zonectl(&dir.0, &env, &["rm", "example.com", "TXT", "@", "--yes"]);
    assert!(ok, "{out}");
    let log = log_handle.lock().unwrap();
    let (_, _, body) = log.iter().filter(|(m, _, _)| m == "POST").nth(1).unwrap();
    assert!(
        body.contains("<Action>DELETE</Action>")
            && body.contains("<Value>\"v=spf1 \" \"-all\"</Value>"),
        "DELETE must send the stored values verbatim: {body}"
    );
}

#[test]
fn apply_prunes_only_listed_types_and_manual_refuses_writes() {
    let dir = setup(
        "[accounts.reg]\nprovider = \"manual\"\n\n[domains.\"example.com\"]\naccount = \"reg\"\ngroup = \"client:bob\"\n",
    );
    let (url, _) = serve(|_, path, _| {
        if path.contains("name=example.com&type=A") {
            json!({ "Status": 0, "Answer": [{ "name": "example.com.", "type": 1, "TTL": 300, "data": "1.1.1.1" }] }).to_string()
        } else {
            json!({ "Status": 0 }).to_string()
        }
    });
    let env = [("ZONECTL_DOH_URL", url.as_str())];
    std::fs::write(
        dir.0.join("zone.toml"),
        "[[record]]\nname = \"@\"\ntype = \"A\"\nvalues = [\"2.2.2.2\"]\n",
    )
    .unwrap();
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &[
            "apply",
            "example.com",
            "-f",
            dir.0.join("zone.toml").to_str().unwrap(),
            "--yes",
        ],
    );
    assert!(
        !ok && out.contains("- 1.1.1.1") && out.contains("+ 2.2.2.2") && out.contains("dashboard"),
        "{out}"
    );
    let (ok, out) = zonectl(
        &dir.0,
        &env,
        &["set", "example.com", "A", "@", "1.1.1.1", "--ttl", "300"],
    );
    assert!(
        ok && out.contains("already matches"),
        "a live change must read as done: {out}"
    );
}

fn requests_for(
    provider: &str,
    account_extra: &str,
    handler: impl Fn(&str, &str, &str) -> String + Send + 'static,
    commands: &[&[&str]],
) -> Vec<(String, String, String)> {
    let (url, log) = serve(handler);
    let dir = setup(&format!(
        "[accounts.p]\nprovider = \"{provider}\"\n{account_extra}\n[domains.\"example.com\"]\naccount = \"p\"\n"
    ));
    let url_var = format!("ZONECTL_{}_URL", provider.to_uppercase());
    let env = [(url_var.as_str(), url.as_str()), ("ZONECTL_P_TOKEN", "t")];
    for args in commands {
        let (ok, out) = zonectl(&dir.0, &env, args);
        assert!(ok, "{provider} {args:?}: {out}");
    }
    log.lock().unwrap().clone()
}

const SET_AND_ADD: &[&[&str]] = &[
    &["set", "example.com", "A", "@", "2.2.2.2", "--yes"],
    &[
        "add",
        "example.com",
        "MX",
        "@",
        "10 mx.example.net",
        "--yes",
    ],
];

fn body_of<'a>(log: &'a [(String, String, String)], method: &str) -> &'a str {
    &log.iter()
        .find(|(m, _, _)| m == method)
        .unwrap_or_else(|| panic!("no {method} in {log:?}"))
        .2
}

#[test]
fn digitalocean_writes_dotted_targets_and_priorities() {
    let log = requests_for(
        "digitalocean",
        "",
        |method, _, _| match method {
            "GET" => json!({ "domain_records": [
            { "id": 7, "type": "A", "name": "@", "data": "1.1.1.1", "ttl": 1800 },
            { "id": 8, "type": "NS", "name": "@", "data": "ns1.digitalocean.com", "ttl": 1800 },
        ], "links": {} })
            .to_string(),
            _ => json!({ "domain_record": {} }).to_string(),
        },
        SET_AND_ADD,
    );
    let put: Value = serde_json::from_str(body_of(&log, "PUT")).unwrap();
    assert_eq!(
        (put["name"].as_str(), put["data"].as_str()),
        (Some("@"), Some("2.2.2.2"))
    );
    let post: Value = serde_json::from_str(body_of(&log, "POST")).unwrap();
    assert_eq!(
        (post["data"].as_str(), post["priority"].as_u64()),
        (Some("mx.example.net."), Some(10))
    );
}

#[test]
fn dnsimple_uses_the_account_from_whoami() {
    let log = requests_for(
        "dnsimple",
        "",
        |method, path, _| {
            match (method, path) {
        ("GET", p) if p.starts_with("/whoami") => json!({ "data": { "account": { "id": 42 } } }).to_string(),
        ("GET", _) => json!({ "data": [
            { "id": 1, "type": "A", "name": "", "content": "1.1.1.1", "ttl": 3600 },
            { "id": 2, "type": "SOA", "name": "", "content": "ns1.dnsimple.com", "ttl": 3600, "system_record": true },
        ], "pagination": { "total_pages": 1 } }).to_string(),
        _ => json!({ "data": {} }).to_string(),
    }
        },
        SET_AND_ADD,
    );
    assert!(
        log.iter()
            .any(|(m, p, _)| m == "PATCH" && p == "/42/zones/example.com/records/1"),
        "{log:?}"
    );
    let post: Value = serde_json::from_str(body_of(&log, "POST")).unwrap();
    assert_eq!(
        (
            post["name"].as_str(),
            post["content"].as_str(),
            post["priority"].as_u64()
        ),
        (Some(""), Some("mx.example.net"), Some(10))
    );
}

#[test]
fn vercel_passes_team_and_mx_priority() {
    let log = requests_for(
        "vercel",
        "options = { team_id = \"team_1\" }\n",
        |method, _, _| match method {
            "GET" => json!({ "records": [
            { "id": "rec_a", "type": "A", "name": "", "value": "1.1.1.1", "ttl": 60 },
        ], "pagination": { "next": null } })
            .to_string(),
            _ => json!({ "uid": "rec_new" }).to_string(),
        },
        SET_AND_ADD,
    );
    assert!(
        log.iter().all(|(_, p, _)| p.contains("teamId=team_1")),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|(m, p, _)| m == "PATCH" && p.starts_with("/v1/domains/records/rec_a")),
        "{log:?}"
    );
    let post: Value = serde_json::from_str(body_of(&log, "POST")).unwrap();
    assert_eq!(
        (post["value"].as_str(), post["mxPriority"].as_u64()),
        (Some("mx.example.net"), Some(10))
    );
}

#[test]
fn bare_command_and_empty_lists_guide_a_new_user() {
    let dir = setup("");
    let (ok, out) = zonectl(&dir.0, &[], &[]);
    assert!(
        ok && out.contains("Get started") && out.contains("zonectl account add"),
        "{out}"
    );
    assert!(!out.contains('\x1b'), "no colour when piped: {out}");
    for args in [
        &["account", "list"][..],
        &["domain", "list"],
        &["groups"],
        &["find", "1.2.3.4"],
    ] {
        let (ok, out) = zonectl(&dir.0, &[], args);
        assert!(
            ok && out.contains("No accounts connected yet"),
            "{args:?}: {out}"
        );
    }
    let (ok, out) = zonectl(&dir.0, &[], &["domain", "import", "cf"]);
    assert!(!ok && out.contains("no accounts connected yet"), "{out}");
    let (ok, out) = zonectl(&dir.0, &[], &["--json"]);
    let status: Value = serde_json::from_str(&out).unwrap();
    assert!(
        ok && status["accounts"] == 0 && status["domains"] == 0,
        "{out}"
    );

    let (ok, out) = zonectl(
        &dir.0,
        &[],
        &["account", "add", "reg", "--provider", "123-reg"],
    );
    assert!(
        ok && out.contains("zonectl domain add example.com --account reg"),
        "{out}"
    );
    let (_, out) = zonectl(&dir.0, &[], &[]);
    assert!(out.contains("no domains tracked yet"), "{out}");
}

#[test]
fn missing_arguments_fail_fast_without_a_terminal() {
    let dir = setup(
        "[accounts.reg]\nprovider = \"manual\"\n\n[domains.\"example.com\"]\naccount = \"reg\"\n",
    );
    for (args, what) in [
        (&["records"][..], "missing a domain"),
        (&["set", "example.com"], "missing a record type"),
        (&["add", "example.com", "A"], "missing a record name"),
        (&["rm", "example.com"], "missing a record (TYPE and NAME)"),
        (&["domain", "add", "x.com"], "missing --account"),
        (&["domain", "move", "example.com"], "missing --group"),
        (&["find"], "missing something to search for"),
        (&["account", "remove"], "missing an account name"),
    ] {
        let (ok, out) = zonectl(&dir.0, &[], args);
        assert!(
            !ok && out.contains(what) && out.contains("run this in a terminal"),
            "{args:?}: {out}"
        );
    }
    let (ok, out) = zonectl(&dir.0, &[], &["account", "add"]);
    assert!(
        !ok && out.contains("pick a provider with --provider"),
        "{out}"
    );
    for v in ["1", "yes", "true"] {
        let (ok, out) = zonectl(&dir.0, &[("ZONECTL_NO_INPUT", v)], &["records"]);
        assert!(
            !ok && out.contains("missing a domain"),
            "ZONECTL_NO_INPUT={v}: {out}"
        );
    }
}

#[test]
fn registrars_without_an_api_map_to_manual() {
    let dir = setup("");
    let (ok, out) = zonectl(
        &dir.0,
        &[],
        &["account", "add", "client-reg", "--provider", "123-reg"],
    );
    assert!(ok, "{out}");
    let (_, out) = zonectl(&dir.0, &[], &["account", "list"]);
    assert!(
        out.contains("client-reg") && out.contains("manual"),
        "{out}"
    );
}

#[test]
#[cfg(unix)]
fn find_reads_each_accounts_key_once_and_json_stays_clean() {
    let (url, _) = serve(|_, path, _| {
        let ok = |result: Value| {
            json!({ "success": true, "result": result, "result_info": { "total_pages": 1 } })
                .to_string()
        };
        if path.starts_with("/zones?") {
            let name = path
                .split("name=")
                .nth(1)
                .unwrap_or("")
                .split('&')
                .next()
                .unwrap_or("")
                .to_string();
            return ok(json!([{ "id": name, "name": name }]));
        }
        let zone = path.split('/').nth(2).unwrap_or("");
        ok(json!([{ "id": "r1", "type": "A", "name": zone, "content": "76.76.21.21", "ttl": 1 }]))
    });
    let dir = setup(
        "[accounts.cf]\nprovider = \"cloudflare\"\nsecrets = { token = \"op://Clients/CF/credential\" }\n\n\
         [domains.\"a.com\"]\naccount = \"cf\"\ngroup = \"client:a\"\n\n\
         [domains.\"b.com\"]\naccount = \"cf\"\ngroup = \"client:b\"\n\n\
         [domains.\"c.com\"]\naccount = \"cf\"\ngroup = \"client:c\"\n",
    );
    let bin = dir.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let op = bin.join("op");
    std::fs::write(
        &op,
        format!(
            "#!/bin/sh\necho call >> {}\nprintf t0k\n",
            dir.0.join("op.log").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&op, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let env = [
        ("ZONECTL_CLOUDFLARE_URL", url.as_str()),
        ("PATH", path.as_str()),
    ];

    let out = Command::new(env!("CARGO_BIN_EXE_zonectl"))
        .args(["find", "76.76.21.21", "--group", "client", "--json"])
        .env("ZONECTL_CONFIG", dir.0.join("config.toml"))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let found: Value = serde_json::from_slice(&out.stdout).expect("stdout is only JSON");
    assert_eq!(found["matches"].as_array().unwrap().len(), 3, "{found}");
    let calls = std::fs::read_to_string(dir.0.join("op.log")).unwrap();
    assert_eq!(
        calls.lines().count(),
        1,
        "1Password was asked {} times",
        calls.lines().count()
    );

    let out = Command::new(env!("CARGO_BIN_EXE_zonectl"))
        .args(["set", "a.com", "A", "@", "76.76.21.21", "--json"])
        .env("ZONECTL_CONFIG", dir.0.join("config.toml"))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[]");
}
