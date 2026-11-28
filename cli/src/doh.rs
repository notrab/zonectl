use crate::http::{Api, Auth};
use anyhow::Result;

pub struct Answer {
    pub name: String,
    pub rtype: String,
    pub ttl: u32,
    pub data: String,
}

pub fn type_name(code: u64) -> String {
    match code {
        1 => "A",
        2 => "NS",
        5 => "CNAME",
        6 => "SOA",
        12 => "PTR",
        15 => "MX",
        16 => "TXT",
        28 => "AAAA",
        33 => "SRV",
        64 => "SVCB",
        65 => "HTTPS",
        257 => "CAA",
        _ => return format!("TYPE{code}"),
    }
    .into()
}

pub fn lookup(name: &str, rtype: &str) -> Result<(u64, Vec<Answer>)> {
    let api =
        Api::new("doh", "https://cloudflare-dns.com/dns-query", Auth::None).label("dns-over-https");
    let res = api.json(
        api.req(reqwest::Method::GET, "")
            .query(&[("name", name), ("type", rtype)])
            .header("accept", "application/dns-json"),
    )?;
    let status = res["Status"].as_u64().unwrap_or(2);
    let answers = res["Answer"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| Answer {
                    name: x["name"]
                        .as_str()
                        .unwrap_or("")
                        .trim_end_matches('.')
                        .to_lowercase(),
                    rtype: type_name(x["type"].as_u64().unwrap_or(0)),
                    ttl: x["TTL"].as_u64().unwrap_or(0) as u32,
                    data: clean(
                        x["type"].as_u64().unwrap_or(0),
                        x["data"].as_str().unwrap_or(""),
                    ),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((status, answers))
}

fn caa(hex: &str) -> Option<String> {
    let bytes: Vec<u8> = hex
        .split_whitespace()
        .skip(2)
        .map(|b| u8::from_str_radix(b, 16).ok())
        .collect::<Option<_>>()?;
    let len = *bytes.get(1)? as usize;
    let tag = std::str::from_utf8(bytes.get(2..2 + len)?).ok()?;
    let value = std::str::from_utf8(bytes.get(2 + len..)?).ok()?;
    Some(format!("{} {tag} \"{value}\"", bytes[0]))
}

fn clean(code: u64, data: &str) -> String {
    if code == 257 && data.starts_with("\\#") {
        return caa(data).unwrap_or_else(|| data.to_string());
    }
    if code == 16 {
        let segs: Vec<&str> = data.split('"').skip(1).step_by(2).collect();
        if !segs.is_empty() {
            return segs.concat();
        }
    }
    if matches!(code, 2 | 5 | 12) {
        data.trim_end_matches('.').to_lowercase()
    } else {
        data.to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_caa_sent_in_generic_form() {
        let hex = "\\# 22 00 05 69 73 73 75 65 6c 65 74 73 65 6e 63 72 79 70 74 2e 6f 72 67";
        assert_eq!(super::clean(257, hex), "0 issue \"letsencrypt.org\"");
    }
}
