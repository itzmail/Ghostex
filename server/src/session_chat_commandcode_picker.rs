//! CDXC:AgentProviders 2026-11-28 WHY:
//! Command Code 1.88's `/model <id>` switches the session's model at once and `/effort <level>` sets the reasoning level directly; both also save the choice in `~/.commandcode/config.json` (`model`, `reasoningEffort[<model>]`), which is where a pick is confirmed, because `/model` prints no line of its own and the screen's `# models:` header scrolls away. An effort the model lacks is answered `◼ Unknown effort "<level>". Supported: …` and changes nothing. The command is pasted, not typed, so a typed `/` cannot open Command Code's completion list.
//! SEE-ALSO: server/src/session_chat_commandcode_models.rs (the lineup and the reading), packages/gx-chat-core/src/menus/option_catalog.rs (the menu).

use super::*;

/// How many times Command Code's screen shows it refused `level`
/// (`◼ Unknown effort "<level>". Supported: …`); a refusal of an earlier pick can still be on screen.
fn effort_refusals(screen: &str, level: &str) -> usize {
    screen
        .matches(&format!("Unknown effort \"{level}\""))
        .count()
}

/// The session's transcript, so a pick is compared with what this session runs.
pub(crate) fn plan_transcript(
    agent: Option<&str>,
    session: &serde_json::Value,
) -> Option<std::path::PathBuf> {
    (agent == Some("command-code")).then_some(())?;
    crate::session_chat::resolve_session_chat_transcript_path(
        crate::session_chat::SessionChatTranscriptAgent::CommandCode,
        crate::server::read_runtime_text(session, "agentSessionId").as_deref(),
        crate::server::read_runtime_text(session, "agentSessionPath").as_deref(),
    )
}

impl PickerDriver<'_> {
    async fn run_commandcode_command(&self, command: &str) -> Result<(), DomainStateError> {
        self.write(&crate::session_chat_send::wrap_terminal_bracketed_paste_text(command))
            .await?;
        // Let the paste land before Enter, so Enter runs the command instead of ending the paste.
        tokio::time::sleep(Duration::from_millis(150)).await;
        self.write(CODEX_SUBMIT).await
    }

    pub(super) async fn drive_commandcode(
        &self,
        plan: &CodexPickerPlan,
    ) -> Result<(), DomainStateError> {
        use crate::session_chat_commandcode_models::{
            configured_effort, configured_model, session_model_and_effort,
        };
        let (running_model, running_effort) =
            session_model_and_effort(plan.commandcode_transcript.as_deref());
        let switches_model =
            !plan.model.is_empty() && running_model.as_deref() != Some(plan.model.as_str());
        if switches_model {
            self.composer_ready("command-code").await?;
            self.run_commandcode_command(&format!("/model {}", plan.model))
                .await?;
            self.wait_for("applied Command Code model", |_| {
                (configured_model().as_deref() == Some(plan.model.as_str())).then_some(())
            })
            .await
            .map_err(|_| {
                unsupported_selection(format!(
                    "Command Code did not switch to {}. Check that your plan offers it.",
                    plan.model
                ))
            })?;
        }
        let model = if plan.model.is_empty() {
            running_model.unwrap_or_default()
        } else {
            plan.model.clone()
        };
        // After a model switch the session runs that model's saved level, not its former one.
        let current_effort = if switches_model {
            configured_effort(&model)
        } else {
            running_effort
        };
        if plan.effort.is_empty() || current_effort.as_deref() == Some(&plan.effort) {
            return Ok(());
        }
        self.composer_ready("command-code").await?;
        let earlier_refusals = self
            .capture()
            .await
            .map_or(0, |screen| effort_refusals(&screen, &plan.effort));
        self.run_commandcode_command(&format!("/effort {}", plan.effort))
            .await?;
        let refused = self
            .wait_for("applied Command Code effort", |screen| {
                if effort_refusals(screen, &plan.effort) > earlier_refusals {
                    return Some(true);
                }
                (configured_effort(&model).as_deref() == Some(&plan.effort)).then_some(false)
            })
            .await
            .map_err(|_| {
                unsupported_selection(format!(
                    "Command Code did not set the reasoning effort to {}.",
                    plan.effort
                ))
            })?;
        if refused {
            return Err(unsupported_selection(format!(
                "Command Code's {model} has no {} reasoning effort.",
                plan.effort
            )));
        }
        Ok(())
    }
}
