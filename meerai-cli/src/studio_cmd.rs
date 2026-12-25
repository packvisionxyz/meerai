use std::fs;

use anyhow::{Context, Result, bail};
use meerai_engine::{StudioBootConfig, boot_studio_runtime};
use meerai_store::StudioParseState;
use meerai_studio::{ArenaModelTarget, EvalRunInput};

use crate::cli::StudioCommand;

pub(crate) async fn run_studio(command: StudioCommand) -> Result<()> {
    let runtime = boot_studio_runtime(StudioBootConfig::default()).await?;
    let engine = runtime.engine;
    match command {
        StudioCommand::Projects { json } => {
            let projects = engine.list_projects()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&projects)?);
            } else if projects.is_empty() {
                println!("No studio projects registered.");
            } else {
                for p in projects {
                    println!(
                        "{}  {}  ({})  {}",
                        p.id,
                        p.name,
                        p.studio_kind.as_str(),
                        p.root_path
                    );
                }
            }
            Ok(())
        }
        StudioCommand::Reindex { project_id } => {
            let summary = engine.reindex_project(&project_id)?;
            println!(
                "Reindexed {}: {} indexed, {} removed, {} warnings, {} errors",
                summary.project_id,
                summary.indexed_count,
                summary.removed_count,
                summary.warning_count,
                summary.error_count
            );
            Ok(())
        }
        StudioCommand::Validate { project_id } => {
            let summary = engine.reindex_project(&project_id)?;
            let assets = engine.list_assets(&project_id, None)?;
            let errors: Vec<_> = assets
                .iter()
                .filter(|a| a.parse_state == StudioParseState::Error)
                .collect();
            if errors.is_empty() {
                println!(
                    "Validated {}: {} assets OK ({} warnings, 0 errors)",
                    summary.project_id,
                    assets.len(),
                    summary.warning_count
                );
                Ok(())
            } else {
                for asset in &errors {
                    eprintln!("ERROR {}: {}", asset.rel_path, asset.diagnostics_json);
                }
                bail!(
                    "validation failed for {} with {} error(s)",
                    project_id,
                    errors.len()
                );
            }
        }
        StudioCommand::Eval {
            project_id,
            suite,
            fail_below,
        } => {
            let raw_suite = fs::read_to_string(&suite)
                .with_context(|| format!("read eval suite {}", suite.display()))?;
            let run = engine
                .run_eval_suite(
                    &project_id,
                    EvalRunInput {
                        suite_asset_id: None,
                        raw_suite: Some(raw_suite),
                        git_ref: None,
                        models: vec![ArenaModelTarget {
                            provider: "local".to_string(),
                            model: "baseline".to_string(),
                            estimated_cost_usd: 0.0,
                            mock_output: None,
                        }],
                        max_eval_cost_usd: None,
                        mock_outputs: Default::default(),
                    },
                )
                .await?;
            println!(
                "Eval run {} ({}): {}",
                run.id,
                run.status.as_str(),
                run.summary_json
            );
            if let Some(threshold) = fail_below {
                let parsed: serde_json::Value = serde_json::from_str(&run.summary_json)?;
                let pass_rate = parsed
                    .get("overall_pass_rate")
                    .or_else(|| parsed.get("pass_rate"))
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                let pct = if pass_rate <= 1.0 {
                    pass_rate * 100.0
                } else {
                    pass_rate
                };
                if pct < threshold {
                    bail!("eval pass rate {pct:.2}% is below threshold {threshold:.2}%");
                }
            }
            Ok(())
        }
    }
}
