//! Stacks epoch schedule as a node reports it, and the Clarity version rules that follow.
//!
//! From epoch 4.1 (Stacks 4.1, SIP-046) a node accepts a new contract only as Clarity 7,
//! sent as an unversioned `SmartContract` payload. Older contracts keep running.

use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// First epoch that accepts only Clarity 7 for new contracts.
pub const CLARITY_7_EPOCH: &str = "4.1";
/// Clarity version that epoch 4.1 assigns to every new contract.
pub const CLARITY_7: u8 = 7;

/// Epoch start heights on Clarinet 4.3's default devnet schedule. Used only when
/// the local node cannot be asked.
fn clarinet_devnet_epoch_start(epoch: &str) -> Option<u64> {
    match epoch {
        "2.0" | "2.05" => Some(100),
        "2.1" => Some(101),
        "2.2" => Some(102),
        "2.3" => Some(103),
        "2.4" => Some(104),
        "2.5" => Some(108),
        "3.0" => Some(142),
        "3.1" => Some(144),
        "3.2" => Some(146),
        "3.3" => Some(148),
        "3.4" => Some(150),
        "4.0" => Some(162),
        "4.1" => Some(170),
        _ => None,
    }
}

/// Epoch schedule from a node's `/v2/pox`.
#[derive(Debug, Clone, PartialEq)]
pub struct EpochSchedule {
    pub current_burn_height: u64,
    /// `(epoch, start burn height)`, e.g. `("4.1", 45300)`, in schedule order.
    pub epochs: Vec<(String, u64)>,
}

impl EpochSchedule {
    pub fn from_pox_json(json: &serde_json::Value) -> Result<Self> {
        let current_burn_height = json
            .get("current_burnchain_block_height")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| anyhow!("/v2/pox response has no current_burnchain_block_height"))?;
        let epochs = json
            .get("epochs")
            .and_then(|v| v.as_array())
            .ok_or_else(|| anyhow!("/v2/pox response has no epochs list"))?
            .iter()
            .filter_map(|entry| {
                let id = entry.get("epoch_id")?.as_str()?;
                let start = entry.get("start_height")?.as_u64()?;
                Some((epoch_name_from_id(id)?, start))
            })
            .collect();
        Ok(Self {
            current_burn_height,
            epochs,
        })
    }

    pub fn start_of(&self, epoch: &str) -> Option<u64> {
        self.epochs
            .iter()
            .find(|(name, _)| name == epoch)
            .map(|(_, start)| *start)
    }

    /// The epoch active at the current burn height.
    pub fn active_epoch(&self) -> Option<&str> {
        self.epochs
            .iter()
            .filter(|(_, start)| *start <= self.current_burn_height)
            .max_by(|a, b| epoch_order(&a.0).total_cmp(&epoch_order(&b.0)))
            .map(|(name, _)| name.as_str())
    }

    /// True once the node accepts new contracts only as Clarity 7.
    pub fn requires_clarity_7(&self) -> bool {
        self.active_epoch()
            .is_some_and(|epoch| epoch_order(epoch) >= epoch_order(CLARITY_7_EPOCH))
    }
}

/// `Epoch41` → `4.1`, `Epoch2_05` → `2.05`, `Epoch30` → `3.0`.
pub fn epoch_name_from_id(id: &str) -> Option<String> {
    let digits = id.strip_prefix("Epoch")?;
    if let Some((major, minor)) = digits.split_once('_') {
        return Some(format!("{major}.{minor}"));
    }
    let mut chars = digits.chars();
    let major = chars.next()?;
    let minor: String = chars.collect();
    if !major.is_ascii_digit() || minor.is_empty() || !minor.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(format!("{major}.{minor}"))
}

/// Sort key for an epoch name. `2.05` sorts between `2.0` and `2.1`.
fn epoch_order(epoch: &str) -> f64 {
    epoch.parse::<f64>().unwrap_or(0.0)
}

/// Clarity version a contract gets in `epoch` when Clarinet.toml names no version.
pub fn default_clarity_for_epoch(epoch: &str) -> u8 {
    match epoch {
        "latest" => CLARITY_7,
        "4.1" => 7,
        "4.0" => 6,
        "3.4" => 5,
        "3.3" => 4,
        "3.0" | "3.1" | "3.2" => 3,
        "2.0" | "2.05" => 1,
        _ if epoch_order(epoch) > epoch_order(CLARITY_7_EPOCH) => CLARITY_7,
        _ => 2,
    }
}

/// Burn height a devnet publish has to wait for, so its epoch is active when it is mined.
/// Prefers the running node's schedule over Clarinet's defaults.
pub fn min_burn_height_for_publish(
    epoch: Option<&str>,
    clarity_version: Option<u8>,
    schedule: Option<&EpochSchedule>,
) -> u64 {
    let start = |name: &str| {
        schedule
            .and_then(|s| s.start_of(name))
            .or_else(|| clarinet_devnet_epoch_start(name))
    };
    let from_epoch = epoch.and_then(|e| start(e.trim()));
    let from_version = match clarity_version {
        Some(v) if v >= 7 => start("4.1"),
        Some(6) => start("4.0"),
        Some(5) => start("3.4"),
        Some(4) => start("3.3"),
        _ => None,
    };
    from_epoch
        .into_iter()
        .chain(from_version)
        .max()
        .unwrap_or(0)
}

pub async fn fetch_epoch_schedule(node: &str) -> Result<EpochSchedule> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let url = format!("{}/v2/pox", node.trim_end_matches('/'));
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        return Err(anyhow!("GET {url} returned {}", response.status()));
    }
    let json: serde_json::Value = response.json().await?;
    EpochSchedule::from_pox_json(&json)
}

#[derive(Debug, serde::Deserialize)]
struct ManifestFile {
    contracts: Option<HashMap<String, ManifestContract>>,
}

#[derive(Debug, serde::Deserialize)]
struct ManifestContract {
    clarity_version: Option<u8>,
    epoch: Option<toml::Value>,
}

/// `(contract, effective Clarity version)` for each contract in Clarinet.toml, sorted by name.
pub fn manifest_clarity_versions(clarinet_toml: &str) -> Result<Vec<(String, u8)>> {
    let manifest: ManifestFile =
        toml::from_str(clarinet_toml).map_err(|e| anyhow!("Failed to parse Clarinet.toml: {e}"))?;
    let mut out: Vec<(String, u8)> = manifest
        .contracts
        .unwrap_or_default()
        .into_iter()
        .map(|(name, entry)| {
            let epoch = match entry.epoch {
                Some(toml::Value::String(s)) => s,
                Some(toml::Value::Float(f)) => f.to_string(),
                Some(toml::Value::Integer(i)) => format!("{i}.0"),
                _ => "latest".to_string(),
            };
            let version = entry
                .clarity_version
                .unwrap_or_else(|| default_clarity_for_epoch(&epoch));
            (name, version)
        })
        .collect();
    out.sort();
    Ok(out)
}

/// Contracts that a Clarity-7-only node would refuse, with their declared version.
pub fn contracts_below_clarity_7(
    versions: &[(String, u8)],
    only: Option<&str>,
) -> Vec<(String, u8)> {
    versions
        .iter()
        .filter(|(name, _)| only.is_none_or(|selected| selected == name))
        .filter(|(_, version)| *version < CLARITY_7)
        .cloned()
        .collect()
}

pub fn clarity_7_required_error(
    network: &str,
    epoch: &str,
    below: &[(String, u8)],
) -> anyhow::Error {
    let list = below
        .iter()
        .map(|(name, version)| format!("  {name} (Clarity {version})"))
        .collect::<Vec<_>>()
        .join("\n");
    anyhow!(
        "{network} is in epoch {epoch}. Since Stacks 4.1 a new contract can only be deployed as Clarity 7.\n\
         These contracts are set to an older version:\n{list}\n\
         In contracts/Clarinet.toml set `clarity_version = 7` and `epoch = \"4.1\"` for each one,\n\
         then run `stacksdapp check && stacksdapp test` (Clarity 7 type-checks more strictly) and deploy again."
    )
}

/// Refuse a deploy that the target node would reject because of the Clarity version.
/// If the node cannot be asked, testnet and mainnet still require Clarity 7 (both are
/// past 4.1); on devnet the deploy goes ahead and the node decides.
pub async fn ensure_contracts_match_node_epoch(
    network: &str,
    node: &str,
    contracts_dir: &Path,
    only: Option<&str>,
) -> Result<Option<EpochSchedule>> {
    let schedule = match fetch_epoch_schedule(node).await {
        Ok(schedule) => schedule,
        Err(e) => {
            stacksdapp_shell::debug(1, format!("[deploy] epoch lookup failed: {e:#}"));
            // Testnet and mainnet are past 4.1 for good, so a failed lookup there must
            // not let a pre-Clarity-7 contract reach the node. Devnet may still be booting.
            if matches!(network, "testnet" | "mainnet") {
                let raw = tokio::fs::read_to_string(contracts_dir.join("Clarinet.toml")).await?;
                let below = contracts_below_clarity_7(&manifest_clarity_versions(&raw)?, only);
                if !below.is_empty() {
                    return Err(clarity_7_required_error(network, CLARITY_7_EPOCH, &below));
                }
            }
            return Ok(None);
        }
    };
    if schedule.requires_clarity_7() {
        let raw = tokio::fs::read_to_string(contracts_dir.join("Clarinet.toml")).await?;
        let below = contracts_below_clarity_7(&manifest_clarity_versions(&raw)?, only);
        if !below.is_empty() {
            let epoch = schedule
                .active_epoch()
                .unwrap_or(CLARITY_7_EPOCH)
                .to_string();
            return Err(clarity_7_required_error(network, &epoch, &below));
        }
    }
    Ok(Some(schedule))
}

/// First `@stacks/transactions` with Clarity 7 support: earlier 7.x versions publish a
/// contract with no version set as Clarity 4, which epoch 4.1 rejects.
pub const MIN_STACKS_TRANSACTIONS: (u64, u64, u64) = (7, 8, 0);

/// Where the deploy script finds `@stacks/transactions`: it resolves from `contracts/`
/// first, then `frontend/`, each walking up through parent `node_modules` like Node does.
pub fn resolve_stacks_transactions(contracts_dir: &Path) -> Option<(PathBuf, String)> {
    let frontend = contracts_dir.join("..").join("frontend");
    for root in [contracts_dir.to_path_buf(), frontend] {
        let Ok(root) = root.canonicalize() else {
            continue;
        };
        for dir in root.ancestors() {
            let manifest = dir.join("node_modules/@stacks/transactions/package.json");
            if let Ok(raw) = std::fs::read_to_string(&manifest) {
                let version = serde_json::from_str::<serde_json::Value>(&raw)
                    .ok()
                    .and_then(|v| {
                        v.get("version")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                return Some((manifest, version));
            }
        }
    }
    None
}

fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim().split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Refuse a Clarity 7 deploy before signing when the project's `@stacks/transactions`
/// would publish it with the wrong version. Projects created before stacksdapp 0.2.6
/// keep 7.6 until `stacksdapp upgrade` raises it.
pub fn ensure_stacks_transactions_supports_clarity_7(
    contracts_dir: &Path,
    only: Option<&str>,
) -> Result<()> {
    let raw = std::fs::read_to_string(contracts_dir.join("Clarinet.toml"))?;
    let deploys_clarity_7 = manifest_clarity_versions(&raw)?
        .iter()
        .filter(|(name, _)| only.is_none_or(|selected| selected == name))
        .any(|(_, version)| *version >= CLARITY_7);
    if !deploys_clarity_7 {
        return Ok(());
    }
    // Not installed at all: the deploy script reports that itself.
    let Some((manifest, version)) = resolve_stacks_transactions(contracts_dir) else {
        return Ok(());
    };
    let (major, minor, patch) = MIN_STACKS_TRANSACTIONS;
    match parse_version(&version) {
        Some(found) if found >= MIN_STACKS_TRANSACTIONS => Ok(()),
        _ => {
            let location = manifest
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            Err(anyhow!(
                "@stacks/transactions {version} is installed at {location}.\n\
                 Deploying Clarity 7 needs {major}.{minor}.{patch} or newer: older versions publish the contract as Clarity 4, which Stacks 4.1 rejects.\n\
                 Run `stacksdapp upgrade` to raise the project's Stacks packages, then deploy again."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn testnet_pox() -> serde_json::Value {
        serde_json::json!({
            "current_burnchain_block_height": 48387,
            "epochs": [
                { "epoch_id": "Epoch2_05", "start_height": 1, "end_height": 2 },
                { "epoch_id": "Epoch34", "start_height": 1806, "end_height": 2702 },
                { "epoch_id": "Epoch40", "start_height": 2702, "end_height": 45300 },
                { "epoch_id": "Epoch41", "start_height": 45300, "end_height": 9223372036854775807u64 }
            ]
        })
    }

    #[test]
    fn epoch_ids_map_to_names() {
        assert_eq!(epoch_name_from_id("Epoch41").as_deref(), Some("4.1"));
        assert_eq!(epoch_name_from_id("Epoch2_05").as_deref(), Some("2.05"));
        assert_eq!(epoch_name_from_id("Epoch30").as_deref(), Some("3.0"));
        assert_eq!(epoch_name_from_id("Epoch10").as_deref(), Some("1.0"));
        assert_eq!(epoch_name_from_id("Nope"), None);
    }

    /// A project dir with `contracts/Clarinet.toml` and optional installed `@stacks/transactions`.
    fn tx_lib_project(
        tag: &str,
        clarity: u8,
        contracts_lib: Option<&str>,
        frontend_lib: Option<&str>,
    ) -> PathBuf {
        let root = std::env::temp_dir().join(format!("epochs-txlib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let contracts = root.join("contracts");
        std::fs::create_dir_all(&contracts).unwrap();
        std::fs::create_dir_all(root.join("frontend")).unwrap();
        let epoch = if clarity >= 7 { "4.1" } else { "4.0" };
        std::fs::write(
            contracts.join("Clarinet.toml"),
            format!("[contracts.counter]\npath = \"contracts/counter.clar\"\nclarity_version = {clarity}\nepoch = \"{epoch}\"\n"),
        )
        .unwrap();
        for (dir, version) in [("contracts", contracts_lib), ("frontend", frontend_lib)] {
            if let Some(version) = version {
                let lib = root.join(dir).join("node_modules/@stacks/transactions");
                std::fs::create_dir_all(&lib).unwrap();
                std::fs::write(
                    lib.join("package.json"),
                    format!("{{\"name\":\"@stacks/transactions\",\"version\":\"{version}\"}}"),
                )
                .unwrap();
            }
        }
        root
    }

    #[test]
    fn clarity_7_deploy_refuses_stacks_transactions_older_than_7_8() {
        let root = tx_lib_project("old", 7, Some("7.6.0"), None);
        let err = ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("@stacks/transactions 7.6.0"), "{err}");
        assert!(err.contains("stacksdapp upgrade"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn clarity_7_deploy_accepts_7_8_and_newer() {
        for (tag, version) in [("78", "7.8.0"), ("79", "7.9.1"), ("8", "8.0.0-beta.1")] {
            let root = tx_lib_project(tag, 7, Some(version), None);
            assert!(
                ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None)
                    .is_ok(),
                "{version}"
            );
            std::fs::remove_dir_all(&root).ok();
        }
    }

    #[test]
    fn version_check_uses_the_copy_the_deploy_script_loads() {
        // contracts/ wins over frontend/, as in the broadcast script.
        let root = tx_lib_project("order", 7, Some("7.6.0"), Some("7.8.0"));
        assert!(
            ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None).is_err()
        );
        std::fs::remove_dir_all(&root).ok();
        // With nothing in contracts/, the frontend copy is used.
        let root = tx_lib_project("fallback", 7, None, Some("7.6.0"));
        let err = ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None)
            .unwrap_err();
        assert!(err.to_string().contains("frontend"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn version_check_skips_when_not_needed_or_not_installed() {
        // Not installed: the broadcast script reports the missing package itself.
        let root = tx_lib_project("missing", 7, None, None);
        assert!(
            ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None).is_ok()
        );
        std::fs::remove_dir_all(&root).ok();
        // No Clarity 7 contract to deploy: older versions still send a versioned publish.
        let root = tx_lib_project("c6", 6, Some("7.6.0"), None);
        assert!(
            ensure_stacks_transactions_supports_clarity_7(&root.join("contracts"), None).is_ok()
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn unreachable_node_still_requires_clarity_7_on_public_networks() {
        // The shell settings are set once per test binary, and the failed lookup below logs
        // through them. Set the same quiet mode as ui::tests so test order cannot matter.
        stacksdapp_shell::init(stacksdapp_shell::Shell {
            verbosity: 0,
            quiet: true,
            format: stacksdapp_shell::Format::Human,
            color: stacksdapp_shell::ColorMode::Never,
        });
        let dir = std::env::temp_dir().join(format!("epochs-offline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Clarinet.toml"),
            "[contracts.legacy]\npath = \"contracts/legacy.clar\"\nclarity_version = 6\nepoch = \"4.0\"\n",
        )
        .unwrap();
        // Port 1 refuses connections, so the epoch lookup fails at once.
        let node = "http://127.0.0.1:1";
        for network in ["testnet", "mainnet"] {
            let err = ensure_contracts_match_node_epoch(network, node, &dir, None)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains("legacy (Clarity 6)"), "{network}: {err}");
        }
        let devnet = ensure_contracts_match_node_epoch("devnet", node, &dir, None).await;
        assert!(matches!(devnet, Ok(None)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn testnet_schedule_requires_clarity_7() {
        let schedule = EpochSchedule::from_pox_json(&testnet_pox()).unwrap();
        assert_eq!(schedule.active_epoch(), Some("4.1"));
        assert_eq!(schedule.start_of("4.1"), Some(45300));
        assert!(schedule.requires_clarity_7());
    }

    #[test]
    fn schedule_before_activation_allows_older_versions() {
        let mut json = testnet_pox();
        json["current_burnchain_block_height"] = serde_json::json!(45299);
        let schedule = EpochSchedule::from_pox_json(&json).unwrap();
        assert_eq!(schedule.active_epoch(), Some("4.0"));
        assert!(!schedule.requires_clarity_7());
    }

    #[test]
    fn manifest_versions_fall_back_to_the_epoch_default() {
        let raw = r#"
[contracts.counter]
path = "contracts/counter.clar"
clarity_version = 7
epoch = "4.1"

[contracts.legacy]
path = "contracts/legacy.clar"
clarity_version = 6
epoch = "4.0"

[contracts.implied]
path = "contracts/implied.clar"
epoch = "3.4"

[contracts.latest]
path = "contracts/latest.clar"
epoch = "latest"

[contracts.float]
path = "contracts/float.clar"
epoch = 2.1
"#;
        let versions = manifest_clarity_versions(raw).unwrap();
        assert_eq!(
            versions,
            vec![
                ("counter".to_string(), 7),
                ("float".to_string(), 2),
                ("implied".to_string(), 5),
                ("latest".to_string(), 7),
                ("legacy".to_string(), 6),
            ]
        );
        let below = contracts_below_clarity_7(&versions, None);
        assert_eq!(
            below.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["float", "implied", "legacy"]
        );
        assert!(contracts_below_clarity_7(&versions, Some("counter")).is_empty());
        assert_eq!(
            contracts_below_clarity_7(&versions, Some("legacy")).len(),
            1
        );
    }

    #[test]
    fn error_names_each_contract_and_the_fix() {
        let message =
            clarity_7_required_error("testnet", "4.1", &[("legacy".into(), 6)]).to_string();
        assert!(message.contains("legacy (Clarity 6)"));
        assert!(message.contains("clarity_version = 7"));
    }

    #[test]
    fn devnet_publish_waits_for_the_contract_epoch() {
        assert_eq!(min_burn_height_for_publish(Some("4.1"), Some(7), None), 170);
        assert_eq!(min_burn_height_for_publish(None, Some(7), None), 170);
        assert_eq!(
            min_burn_height_for_publish(Some("latest"), Some(7), None),
            170
        );
        assert_eq!(min_burn_height_for_publish(Some("4.0"), Some(6), None), 162);
        assert_eq!(min_burn_height_for_publish(Some("3.4"), Some(5), None), 150);
        assert_eq!(min_burn_height_for_publish(None, None, None), 0);
    }

    #[test]
    fn devnet_publish_prefers_the_node_schedule() {
        let schedule = EpochSchedule {
            current_burn_height: 120,
            epochs: vec![("4.0".into(), 162), ("4.1".into(), 200)],
        };
        assert_eq!(
            min_burn_height_for_publish(Some("4.1"), Some(7), Some(&schedule)),
            200
        );
    }
}
