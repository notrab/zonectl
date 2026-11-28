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
}
