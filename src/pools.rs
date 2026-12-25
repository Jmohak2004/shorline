//! Chain value pools, as reported by a Zebra node's `getblockchaininfo`
//! (`valuePools`). Used for the shielded-pool snapshot and to cross-check
//! the reconstructed transparent UTXO set to the zatoshi.

use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;

pub const DEFAULT_POOLS_URL: &str = "https://mainnet.zcashexplorer.app/api/v1/blockchain-info";
/// Asked only when the default source fails. Same fields, wrapped in `data`.
pub const BACKUP_POOLS_URL: &str = "https://api.zecblock.com/v1/network/blockchain-info";

#[derive(Clone, Debug, Serialize)]
pub struct Pools {
    /// The URL that answered.
    #[serde(skip)]
    pub source: String,
    pub height: u32,
    pub best_block_hash: String,
    pub node_build: String,
    /// Zatoshis per pool id ("transparent", "sprout", "sapling", "orchard", "ironwood", "lockbox", …).
    pub zat: BTreeMap<String, u64>,
}

impl Pools {
    pub fn get(&self, id: &str) -> u64 {
        self.zat.get(id).copied().unwrap_or(0)
    }
}

/// Fetch from `url`. The default source has a backup; a URL chosen with `--pools-url` does not.
pub fn fetch(url: &str) -> Result<Pools> {
    match fetch_one(url) {
        Err(e) if url == DEFAULT_POOLS_URL => {
            eprintln!("{url} failed ({e:#}); trying {BACKUP_POOLS_URL}");
            fetch_one(BACKUP_POOLS_URL)
        }
        result => result,
    }
}

fn fetch_one(url: &str) -> Result<Pools> {
    let v: serde_json::Value = ureq::get(url)
        .set(
            "User-Agent",
            concat!("shorline/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .with_context(|| format!("GET {url}"))?
        .into_json()?;
    parse(url, &v)
}

fn parse(source: &str, v: &serde_json::Value) -> Result<Pools> {
    let v = v.get("data").unwrap_or(v);
    let height = v["blocks"].as_u64().context("missing `blocks`")? as u32;
    let mut zat = BTreeMap::new();
    for p in v["valuePools"].as_array().context("missing `valuePools`")? {
        let id = p["id"].as_str().context("pool without id")?.to_string();
        let z = p["chainValueZat"]
            .as_u64()
            .context("pool without chainValueZat")?;
        zat.insert(id, z);
    }
    Ok(Pools {
        source: source.to_string(),
        height,
        best_block_hash: v["bestblockhash"].as_str().unwrap_or_default().to_string(),
        node_build: v["build"].as_str().unwrap_or_default().to_string(),
        zat,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_and_enveloped_responses() {
        let plain = serde_json::json!({
            "blocks": 3714630,
            "bestblockhash": "00ab",
            "valuePools": [
                { "id": "transparent", "chainValueZat": 1212099374391966u64 },
                { "id": "lockbox", "chainValueZat": 8513974828779u64 }
            ]
        });
        let enveloped = serde_json::json!({ "data": plain, "meta": { "network": "mainnet" } });
        for v in [&plain, &enveloped] {
            let p = parse("https://example.org", v).unwrap();
            assert_eq!(p.height, 3714630);
            assert_eq!(p.best_block_hash, "00ab");
            assert_eq!(p.get("transparent"), 1212099374391966);
            assert_eq!(p.get("lockbox"), 8513974828779);
            assert_eq!(p.source, "https://example.org");
        }
    }
}
