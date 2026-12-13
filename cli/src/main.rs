use anyhow::Result;
use clap::{ArgAction, CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};
use colored::Colorize;
use serde_json::json;
use stacksdapp_shell::{self as shell, status};
use std::io;
use std::process::ExitCode;

mod commands {
    pub mod doctor;
}
mod error;

use commands::doctor;
use error::{code_name_for, exit_code_for, CliError};

const CLI_BEFORE_HELP: &str = r#"
  ┌─ Scaffold Stacks ─────────────────────────────────────────┐
  │  Clarity contracts · Next.js · Bitcoin L2 (Stacks)         │
  │  new · dev · generate · deploy · test — one workspace.      │
  └───────────────────────────────────────────────────────────┘
"#;

#[derive(Parser)]
#[command(
    name = "stacksdapp",
    version,
    about = "Full-stack toolkit for Stacks: scaffold, run, and ship Clarity + Next.js apps.",
    before_help = CLI_BEFORE_HELP,
    after_help = "Examples:\n  stacksdapp new my-dapp && cd my-dapp && stacksdapp dev\n  stacksdapp dev --network devnet\n  stacksdapp generate\n  stacksdapp deploy --network testnet\n  stacksdapp doctor --json\n  cd frontend && stacksdapp check   # walks up to project root\n  stacksdapp --root ../my-dapp test\n  stacksdapp completions zsh > ~/.zfunc/_stacksdapp"
)]
struct Cli {
    /// Verbosity (-v, -vv, …). Higher values print more diagnostic detail.
    #[arg(short = 'v', long = "verbosity", action = ArgAction::Count, global = true)]
    verbosity: u8,

    /// Suppress non-error log messages
    #[arg(short = 'q', long, global = true, conflicts_with = "verbosity")]
    quiet: bool,

    /// Color of log messages: auto | always | never
    #[arg(long, global = true, default_value = "auto", value_parser = ["auto", "always", "never"])]
    color: String,

    /// Format command results as JSON (implies quiet human logs)
    #[arg(long, global = true)]
    json: bool,

    /// Project root (default: walk up for stacksdapp.toml or contracts/Clarinet.toml)
    #[arg(long, global = true, value_name = "PATH", env = "STACKSDAPP_ROOT")]
    root: Option<std::path::PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Scaffold a new monorepo workspace
    New {
        /// Project name (single directory segment: letters, digits, -, _)
        name: String,
        /// Skip git init
        #[arg(long)]
        no_git: bool,
    },
    /// Start Clarinet, or the Next.js app for a chosen network
    ///
    /// `stacksdapp dev`                  Clarinet devnet in this terminal (Docker)
    /// `stacksdapp dev --network devnet` Next.js against that local chain
    /// `stacksdapp dev --network testnet|mainnet` Next.js against the public network
    Dev {
        /// Frontend target. Omit to run the Clarinet devnet toolchain in this terminal.
        #[arg(long, value_parser = ["devnet", "testnet", "mainnet"])]
        network: Option<String>,
        /// Unused. Deploy with `stacksdapp deploy` in another terminal.
        #[arg(long)]
        auto_deploy: bool,
        /// Unused. Clarinet keeps its own chain state; reset with `stacksdapp clean`.
        #[arg(long)]
        keep_state: bool,
    },
    /// Parse contracts and regenerate TypeScript bindings
    Generate {
        /// Watch contracts and regenerate bindings on change
        #[arg(long)]
        watch: bool,
    },
    /// Adopt an existing Clarinet project in the current directory
    Init,
    /// Add a new Clarity contract: stacksdapp add <name> [--template blank|sip010|sip009]
    Add {
        /// Contract name (Clarity id: letter, then letters/digits/-/_; max 40)
        name: String,
        /// Template to use
        #[arg(long, default_value = "blank", value_parser = ["blank", "sip010", "sip009"])]
        template: String,
        /// Clarity language version for the new contract (default 7). Since Stacks 4.1, testnet
        /// and mainnet accept new contracts only as Clarity 7; 4–6 remain for simnet tests.
        #[arg(long, default_value_t = stacksdapp_scaffold::DEFAULT_CLARITY_VERSION, value_parser = clap::value_parser!(u8).range(4..=7))]
        clarity_version: u8,
    },
    /// Remove a contract, its test, and its Clarinet.toml entry, then regenerate bindings
    Remove {
        /// Contract name to remove
        name: String,
    },
    /// Deploy contracts to a network (defaults.network from stacksdapp.toml when omitted)
    Deploy {
        #[arg(long, value_parser = ["devnet", "testnet", "mainnet"])]
        network: Option<String>,
        /// Deploy a single contract by name (must exist in contracts/Clarinet.toml)
        #[arg(long)]
        contract: Option<String>,
        /// Generate plan and fee estimate without broadcasting transactions
        #[arg(long)]
        dry_run: bool,
        /// Skip interactive confirmation and auto-answer Clarinet fee prompts
        /// (required for non-interactive testnet/mainnet deploys)
        #[arg(short = 'y', long)]
        yes: bool,
        /// After broadcast, poll the node until contracts appear on chain (testnet/mainnet only).
        /// Default: exit once transactions are in the mempool (faster; verify txids on explorer).
        #[arg(long)]
        wait_confirm: bool,
        /// Fail instead of auto-versioning contract names on redeploy (e.g. counter → counter-v2)
        #[arg(long)]
        no_auto_version: bool,
    },
    /// Run contract and frontend tests (vitest)
    Test,
    /// Type-check all Clarity contracts
    Check,
    /// Remove generated files and reset a running local devnet chain to the snapshot. Does not stop the devnet process.
    Clean {
        /// Skip confirmation prompt
        #[arg(long)]
        force: bool,
    },
    /// Check all prerequisites and print a status report
    Doctor {
        /// Treat warnings as failures (non-zero exit)
        #[arg(long)]
        strict: bool,
    },
    /// Refresh dependencies and regenerate bindings
    Upgrade,
    /// Generate shell completions (bash, zsh, fish, powershell, elvish)
    #[command(visible_alias = "com")]
    Completions {
        /// Target shell
        #[arg(value_enum)]
        shell: Shell,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    init_shell(&cli);
    shell::debug(
        1,
        format!(
            "stacksdapp starting (verbosity={}, quiet={}, json={}, color={})",
            cli.verbosity, cli.quiet, cli.json, cli.color
        ),
    );

    match dispatch(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let code = exit_code_for(&e);
            let kind = code_name_for(&e);
            if shell::is_json() {
                // Always emit failure JSON so automation sees errors even if a prior
                // success payload was written (e.g. dev crashed after ready).
                shell::emit_json(&json!({
                    "ok": false,
                    "command": "stacksdapp",
                    "error": e.to_string(),
                    "code": kind,
                    "exit_code": code,
                }));
            } else {
                eprintln!("Error: {e:#}");
                shell::debug(1, format!("exit_code={code} ({kind})"));
            }
            ExitCode::from(code as u8)
        }
    }
}

fn init_shell(cli: &Cli) {
    let color = shell::ColorMode::parse(&cli.color).unwrap_or(shell::ColorMode::Auto);
    let format = if cli.json {
        shell::Format::Json
    } else {
        shell::Format::Human
    };
    shell::init(shell::Shell {
        verbosity: cli.verbosity,
        quiet: cli.quiet,
        format,
        color,
    });
}

async fn dispatch(cli: Cli) -> Result<()> {
    enter_project_context(&cli)?;

    match cli.command {
        Commands::New { name, no_git } => {
            stacksdapp_scaffold::new_project(&name, !no_git)
                .await
                .map_err(map_scaffold_err)?;
            emit_command_ok("new", json!({ "name": name, "git": !no_git }));
            Ok(())
        }
        Commands::Dev {
            network,
            auto_deploy,
            keep_state,
        } => {
            // Bare `stacksdapp dev` is the Clarinet toolchain. A network flag
            // starts only the frontend, including `--network devnet`.
            if network.is_none() {
                require_clarinet()?;
            }
            stacksdapp_process_supervisor::dev(network.as_deref(), auto_deploy, keep_state).await
        }
        Commands::Generate { watch } => run_generate(watch).await,
        Commands::Init => {
            stacksdapp_scaffold::init_project()
                .await
                .map_err(map_scaffold_err)?;
            emit_command_ok("init", json!({}));
            Ok(())
        }
        Commands::Add {
            name,
            template,
            clarity_version,
        } => {
            stacksdapp_scaffold::add_contract(&name, &template, clarity_version)
                .await
                .map_err(map_scaffold_err)?;
            emit_command_ok(
                "add",
                json!({ "name": name, "template": template, "clarity_version": clarity_version }),
            );
            Ok(())
        }
        Commands::Remove { name } => {
            stacksdapp_scaffold::remove_contract(&name)
                .await
                .map_err(map_scaffold_err)?;
            emit_command_ok("remove", json!({ "name": name }));
            Ok(())
        }
        Commands::Deploy {
            network,
            contract,
            dry_run,
            yes,
            wait_confirm,
            no_auto_version,
        } => {
            let network = resolve_default_network(network.as_deref())?;
            require_clarinet()?;
            let outcome = stacksdapp_deployer::deploy(
                &network,
                contract.as_deref(),
                dry_run,
                yes,
                wait_confirm,
                no_auto_version,
            )
            .await
            .map_err(|e| {
                let msg = format!("{e:#}");
                let lower = msg.to_ascii_lowercase();
                if lower.contains("refusing to deploy")
                    || lower.contains("aborted")
                    || lower.contains("confirmation cancelled")
                {
                    anyhow::Error::new(CliError::Aborted(msg))
                } else {
                    anyhow::Error::new(CliError::Deploy(msg))
                }
            })?;
            emit_command_ok(
                "deploy",
                json!({
                    "network": network,
                    "contract": contract,
                    "dry_run": dry_run,
                    "yes": yes,
                    "wait_confirm": wait_confirm,
                    "no_auto_version": no_auto_version,
                    "status": outcome.status,
                    "block_height": outcome.block_height,
                }),
            );
            Ok(())
        }
        Commands::Test => run_test().await,
        Commands::Check => {
            require_clarinet()?;
            run_check().await
        }
        Commands::Clean { force } => run_clean(force).await,
        Commands::Doctor { strict } => doctor::run(strict).await,
        Commands::Upgrade => {
            stacksdapp_scaffold::upgrade_project()
                .await
                .map_err(map_scaffold_err)?;
            emit_command_ok("upgrade", json!({}));
            Ok(())
        }
        Commands::Completions { shell } => print_completions(shell),
    }
}

/// Commands that run Clarinet need a version that understands epoch 4.1 / Clarity 7.
fn require_clarinet() -> Result<()> {
    match stacksdapp_deployer::clarinet_requirement_problem() {
        Some(problem) => Err(anyhow::Error::new(CliError::Prerequisite(problem))),
        None => Ok(()),
    }
}

fn emit_command_ok(command: &str, details: serde_json::Value) {
    if !shell::is_json() {
        return;
    }
    let mut payload = json!({ "ok": true, "command": command });
    if let (Some(base), Some(extra)) = (payload.as_object_mut(), details.as_object()) {
        for (key, value) in extra {
            base.insert(key.clone(), value.clone());
        }
    }
    shell::emit_json(&payload);
}

fn resolve_default_network(cli_value: Option<&str>) -> Result<String> {
    if let Some(value) = cli_value {
        return Ok(value.to_string());
    }
    let root = std::env::current_dir().ok();
    let config = root
        .as_deref()
        .and_then(|cwd| shell::load_config(cwd).ok())
        .unwrap_or_default();
    let network = config
        .defaults
        .and_then(|defaults| defaults.network)
        .unwrap_or_else(|| "devnet".to_string());
    shell::validate_network(&network).map_err(|e| anyhow::anyhow!(e))?;
    Ok(network)
}

fn map_scaffold_err(e: anyhow::Error) -> anyhow::Error {
    let msg = format!("{e:#}");
    let lower = msg.to_ascii_lowercase();
    if lower.contains("invalid project name")
        || lower.contains("invalid contract name")
        || lower.contains("cannot contain path")
        || lower.contains("cannot be an absolute path")
        || lower.contains("must be a single directory")
        || lower.contains("must be at most")
        || lower.contains("cannot be empty")
        || lower.contains("cannot be '.' or '..'")
    {
        anyhow::Error::new(CliError::Validation(msg))
    } else {
        e
    }
}

fn print_completions(shell: Shell) -> Result<()> {
    use std::io::Write;

    let mut cmd = Cli::command();
    let mut buf = Vec::new();
    generate(shell, &mut cmd, "stacksdapp", &mut buf);
    match io::stdout().write_all(&buf) {
        Ok(()) => Ok(()),
        // `… | head` closes the pipe early — not a real failure.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.into()),
    }
}

///  -style root discovery: chdir into the project before path-relative commands.
fn enter_project_context(cli: &Cli) -> Result<()> {
    use std::env;

    match &cli.command {
        // Create / diagnose / completions relative to the caller's cwd — do not walk up.
        Commands::New { .. } | Commands::Doctor { .. } | Commands::Completions { .. } => Ok(()),

        // Init: prefer nearest Clarinet or scaffold root, else stay in cwd.
        Commands::Init => {
            if let Some(ref explicit) = cli.root {
                let root = if explicit.is_absolute() {
                    explicit.clone()
                } else {
                    env::current_dir()?.join(explicit)
                };
                let root = root.canonicalize().map_err(|e| {
                    anyhow::Error::new(CliError::Project(format!(
                        "Invalid --root '{}': {e}",
                        explicit.display()
                    )))
                })?;
                let is_ok = root.join(shell::CONFIG_FILE).is_file()
                    || root.join("contracts").join("Clarinet.toml").is_file()
                    || root.join("Clarinet.toml").is_file();
                if !is_ok {
                    return Err(CliError::Project(format!(
                        "Directory '{}' is not a Clarinet/stacksdapp project.",
                        root.display()
                    ))
                    .into());
                }
                env::set_current_dir(&root)?;
                shell::debug(1, format!("init: using --root {}", root.display()));
                return Ok(());
            }
            let cwd = env::current_dir()?;
            if let Some(root) = shell::find_init_root(&cwd) {
                if root != cwd {
                    shell::debug(1, format!("init: walking up to {}", root.display()));
                    env::set_current_dir(&root)?;
                } else {
                    shell::debug(1, format!("init: project root {}", root.display()));
                }
            }
            Ok(())
        }

        // All other commands require a scaffold project root.
        _ => {
            let root = shell::enter_scaffold_root(cli.root.as_deref()).map_err(|msg| {
                anyhow::Error::new(
                    if msg.to_ascii_lowercase().contains("invalid --root")
                        || msg.contains("No stacksdapp project")
                        || msg.contains("is not a stacksdapp project")
                    {
                        CliError::Project(msg)
                    } else {
                        CliError::Other(msg)
                    },
                )
            })?;
            shell::debug(1, format!("project root {}", root.display()));
            if let Ok(cfg) = shell::load_config(&root) {
                if let Some(name) = cfg.project.and_then(|p| p.name) {
                    shell::debug(1, format!("stacksdapp.toml project.name={name}"));
                }
            }
            Ok(())
        }
    }
}

async fn run_generate(watch: bool) -> Result<()> {
    use std::path::Path;
    stacksdapp_codegen::generate_all()
        .await
        .map_err(|e| CliError::Generate(format!("{e:#}")))?;
    if watch {
        status(
            "[generate] Watching contracts/contracts for .clar changes..."
                .cyan()
                .to_string(),
        );
        stacksdapp_watcher::watch_contracts(Path::new("contracts/contracts"))
            .await
            .map_err(|e| CliError::Generate(format!("{e:#}")))?;
    }
    if shell::is_json() {
        shell::emit_json(&json!({ "ok": true, "command": "generate", "watch": watch }));
    }
    Ok(())
}

async fn run_test() -> Result<()> {
    if tokio::fs::metadata("contracts/Clarinet.toml")
        .await
        .is_err()
    {
        return Err(CliError::Project(
            "No scaffold-stacks project found. Run from the directory created by stacksdapp new"
                .into(),
        )
        .into());
    }

    run_vitest_suite("contracts", "contract", VitestRunMode::NpmScript).await?;

    if tokio::fs::metadata("frontend/package.json").await.is_ok() {
        run_vitest_suite("frontend", "frontend", VitestRunMode::RunPassWithNoTests).await?;
    }

    status("All tests passed.".green().bold().to_string());
    if shell::is_json() {
        shell::emit_json(&json!({ "ok": true, "command": "test" }));
    }
    Ok(())
}

enum VitestRunMode {
    /// Uses `npm run test` (contracts use `vitest run` in package.json).
    NpmScript,
    /// Runs `vitest run --passWithNoTests` so empty frontend suites still pass.
    RunPassWithNoTests,
}

async fn ensure_npm_dependencies(dir: &str) -> Result<()> {
    use tokio::process::Command;

    if tokio::fs::metadata(format!("{dir}/node_modules"))
        .await
        .is_ok()
    {
        return Ok(());
    }

    status(
        format!("[test] Installing {dir} dependencies...")
            .cyan()
            .to_string(),
    );
    let subcommand = if tokio::fs::metadata(format!("{dir}/package-lock.json"))
        .await
        .is_ok()
    {
        "ci"
    } else {
        "install"
    };
    let install = Command::new("npm")
        .arg(subcommand)
        .args([
            "--no-audit",
            "--no-fund",
            "--prefer-offline",
            "--progress=false",
            "--loglevel=error",
        ])
        .current_dir(dir)
        .status()
        .await;

    match install {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(CliError::Other(format!("npm install failed in {dir}/")).into()),
        Err(_) => Err(CliError::Prerequisite(
            "Node.js >=20 is required. Install from nodejs.org".into(),
        )
        .into()),
    }
}

async fn run_vitest_suite(dir: &str, label: &str, mode: VitestRunMode) -> Result<()> {
    use tokio::process::Command;

    ensure_npm_dependencies(dir).await?;

    status(
        format!("[test] Running {label} tests (vitest)...")
            .cyan()
            .to_string(),
    );
    shell::debug(1, format!("vitest cwd={dir}"));

    let status_code = match mode {
        VitestRunMode::NpmScript | VitestRunMode::RunPassWithNoTests => {
            Command::new("npm")
                .args(["run", "test"])
                .current_dir(dir)
                .status()
                .await
        }
    };

    match status_code {
        Ok(s) if s.success() => {
            status(
                format!("[test] {} tests passed.", capitalize_test_label(label))
                    .green()
                    .to_string(),
            );
            Ok(())
        }
        Ok(_) => {
            Err(CliError::Test(format!("{} tests failed.", capitalize_test_label(label))).into())
        }
        Err(_) => Err(CliError::Prerequisite(
            "Node.js >=20 is required. Install from nodejs.org".into(),
        )
        .into()),
    }
}

fn capitalize_test_label(label: &str) -> String {
    let mut chars = label.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

async fn run_check() -> Result<()> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::process::Command;
    use tokio::sync::mpsc;

    status(
        "[check] Type-checking Clarity contracts..."
            .cyan()
            .to_string(),
    );

    let mut child = Command::new("clarinet")
        .args(["check"])
        .current_dir("contracts")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| {
            CliError::Prerequisite(
                "clarinet is required. Install: brew install clarinet, or download a release from https://github.com/stx-labs/clarinet/releases"
                    .into(),
            )
        })?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| CliError::Check("failed to open clarinet stdin".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| CliError::Check("failed to open clarinet stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| CliError::Check("failed to open clarinet stderr".into()))?;

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let tx_out = tx.clone();
    let tx_err = tx.clone();
    drop(tx);
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx_out.send(line).is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx_err.send(line).is_err() {
                break;
            }
        }
    });

    while let Some(line) = rx.recv().await {
        println!("{line}");
        // Clarinet asks this when the simnet plan changed. Answering keeps
        // `stacksdapp check` from hanging in CI and agent sessions.
        if line.contains("Overwrite?") {
            let _ = stdin.write_all(b"y\n").await;
            let _ = stdin.flush().await;
        }
    }

    match child.wait().await {
        Ok(s) if s.success() => {
            status(
                "[check] All contracts passed type-checking."
                    .green()
                    .to_string(),
            );
            if shell::is_json() {
                shell::emit_json(&json!({ "ok": true, "command": "check" }));
            }
            Ok(())
        }
        Ok(_) => Err(CliError::Check(
            "Clarity type-check failed. Fix the errors reported above.".into(),
        )
        .into()),
        Err(e) => Err(CliError::Check(format!("clarinet check failed to finish: {e}")).into()),
    }
}

async fn run_clean(force: bool) -> Result<()> {
    use std::io::{self, IsTerminal, Write};
    use std::path::{Path, PathBuf};
    use tokio::fs;

    if !Path::new("contracts/Clarinet.toml").exists() {
        return Err(CliError::Project(
            "No scaffold-stacks project found. Run from the directory created by stacksdapp new"
                .into(),
        )
        .into());
    }

    let mut targets: Vec<(PathBuf, &'static str)> = Vec::new();
    let generated_dir = PathBuf::from("frontend/src/generated");
    if generated_dir.exists() {
        targets.push((generated_dir.clone(), "directory"));
    }
    for dir in ["contracts/.cache", "contracts/.devnet"] {
        let path = PathBuf::from(dir);
        if path.exists() {
            targets.push((path, "directory"));
        }
    }
    for auto_generated in ["Simnet.toml", "Epoch25.toml", "Epoch30.toml"] {
        let path = Path::new("contracts/settings").join(auto_generated);
        if path.exists() {
            targets.push((path, "file"));
        }
    }

    let devnet_up = !stacksdapp_process_supervisor::running_project_devnet_containers().is_empty();
    if targets.is_empty() && !devnet_up {
        status(
            "[clean] Nothing to remove. A running devnet was left up."
                .green()
                .to_string(),
        );
        if shell::is_json() {
            shell::emit_json(&json!({
                "ok": true,
                "command": "clean",
                "removed": [],
                "chain_reset": false,
            }));
        }
        return Ok(());
    }

    if !targets.is_empty() {
        status("[clean] Will remove:".cyan().to_string());
        for (path, kind) in &targets {
            status(format!("  • {} ({kind})", path.display()));
        }
    }
    if devnet_up {
        status(
            "[clean] Will reset the running devnet chain to the snapshot. The devnet process stays up."
                .cyan()
                .to_string(),
        );
    }

    if !force {
        if shell::is_json() || !io::stdin().is_terminal() {
            return Err(CliError::Aborted(
                "Refusing to clean without confirmation in a non-interactive terminal.\n\
                 Re-run with: stacksdapp clean --force"
                    .into(),
            )
            .into());
        }
        print!("\nType 'y' to confirm deletion: ");
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        if input.trim() != "y" {
            return Err(CliError::Aborted("Clean aborted.".into()).into());
        }
    }

    status(
        "[clean] Removing generated files and devnet state..."
            .cyan()
            .to_string(),
    );

    let live_session = stacksdapp_process_supervisor::reset_running_devnet_chain().await?;

    let mut removed = Vec::new();
    for (path, kind) in &targets {
        let keep_session = live_session.as_deref().is_some_and(|session| {
            *kind == "directory"
                && (path.ends_with(".cache") || path.ends_with(".devnet"))
                && stacksdapp_process_supervisor::dev_cache_holds_session(path, session)
        });
        if keep_session {
            stacksdapp_process_supervisor::remove_dev_cache(path, live_session.as_deref())?;
            status(
                format!(
                    "[clean] Removed old files in {} and kept the live devnet session",
                    path.display()
                )
                .yellow()
                .to_string(),
            );
        } else {
            match *kind {
                "directory" => fs::remove_dir_all(path).await?,
                _ => fs::remove_file(path).await?,
            }
            status(
                format!("[clean] Removed {}", path.display())
                    .yellow()
                    .to_string(),
            );
        }
        removed.push(path.display().to_string());
    }

    fs::create_dir_all(&generated_dir).await?;
    fs::write(
        generated_dir.join("deployments.json"),
        r#"{ "network": "", "deployed_at": "", "contracts": {} }"#,
    )
    .await?;

    if live_session.is_some() {
        status(
            "[clean] Done. The running devnet was reset to the snapshot and left up. The next deploy uses the current contract name. Run `stacksdapp generate` to regenerate bindings."
                .green()
                .to_string(),
        );
    } else {
        status(
            "[clean] Done. No devnet was running. The next `stacksdapp dev` starts a fresh chain. Run `stacksdapp generate` to regenerate bindings."
                .green()
                .to_string(),
        );
    }
    if shell::is_json() {
        shell::emit_json(&json!({
            "ok": true,
            "command": "clean",
            "removed": removed,
            "chain_reset": live_session.is_some(),
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{emit_command_ok, resolve_default_network};
    use serde_json::json;
    use std::fs;
    use std::sync::Mutex;

    static CWD_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn cli_flag_overrides_config_default_network() {
        assert_eq!(resolve_default_network(Some("mainnet")).unwrap(), "mainnet");
    }

    #[test]
    fn config_default_network_is_used_when_flag_missing() {
        let _guard = CWD_LOCK.lock().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("stacksdapp.toml"),
            "[defaults]\nnetwork = \"testnet\"\n",
        )
        .unwrap();
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(tmp.path()).unwrap();
        let resolved = resolve_default_network(None).unwrap();
        std::env::set_current_dir(&cwd).unwrap();
        assert_eq!(resolved, "testnet");
    }

    #[test]
    fn invalid_config_default_network_is_rejected() {
        let _guard = CWD_LOCK.lock().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("stacksdapp.toml"),
            "[defaults]\nnetwork = \"staging\"\n",
        )
        .unwrap();
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(tmp.path()).unwrap();
        let resolved = resolve_default_network(None);
        std::env::set_current_dir(&cwd).unwrap();
        assert!(resolved.is_err());
    }

    #[test]
    fn emit_command_ok_is_noop_without_json_mode() {
        emit_command_ok("new", json!({ "name": "demo", "git": true }));
    }
}
