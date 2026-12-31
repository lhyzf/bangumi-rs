//! MCP clients launch their own stdio processes. The badge shows permission
//! and the latest logged activity, not an active connection count.

use super::*;
use crate::state::McpAccess;
use bangumi_view_logic::ai_access;

/// The server's name in a client's configuration file (Argus names its own
/// "argus", `protocol.rs:202`).
const MCP_NAME: &str = "bangumi";

/// Text shown in a framed box below a card's title, as it will be copied
/// (Argus `settings/ai.rs::ai_copied_text`: 10/8 px padding, 1 px stroke,
/// 6 px radius, `layer_strong` fill, `font(12)` ink; the command in the
/// monospaced family).
fn copied_text(p: &theme::Palette, text: String, mono: bool) -> AnyElement {
    let body = div()
        .px(px(10.))
        .py(px(8.))
        .border_1()
        .border_color(p.stroke)
        .rounded(px(6.))
        .bg(p.layer_strong)
        .text_size(theme::caption())
        .text_color(p.ink);
    let body = if mono {
        body.font_family(theme::mono_font())
    } else {
        body
    };
    body.child(if text.is_empty() {
        format::missing()
    } else {
        text
    })
    .into_any_element()
}

impl View {
    /// The "AI 访问" section: the switch and its two permission rows, then
    /// the status and setup cards Argus shows while it is on.
    pub(super) fn settings_ai_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        let s = self.app.settings.clone();
        let on = s.mcp_enabled;
        let demo = self.app.service.read(|service| service.is_demo());
        let exe = std::env::current_exe().ok();
        // MSIX ships only the GUI. On macOS the same executable that saved
        // the session can reuse its Keychain access when serving MCP.
        let (program, args) = ai_access::mcp_command(
            exe.as_deref(),
            demo,
            cfg!(target_os = "macos") || bangumi_core::MICROSOFT_STORE,
        );
        let cli = program.to_string_lossy().into_owned();

        // AI 访问：主开关 + 依赖它的写操作 + 审计日志；desc 写能力边界，
        // scope 行写不提供的部分（Argus `settings.ai.{title,desc,scope}`）。
        let master = self
            .setting_row_scope(
                SET_MCP_ENABLED,
                &theme::label("settings.ai.enable"),
                &theme::label("settings.ai.enableDesc"),
                &theme::label("settings.ai.scope"),
                switch_control(&p, on, Action::ToggleMcpEnabled, window, cx),
            )
            .with_terms(["MCP".to_owned()]);
        let write = self
            .setting_row(
                SET_MCP_WRITE,
                &theme::label("settings.ai.write"),
                &theme::label("settings.ai.writeDesc"),
                switch_control(&p, s.mcp_write_enabled, Action::ToggleMcpWrite, window, cx),
            )
            .folded("mcp-write", on);
        let log = self
            .setting_row_in(
                SET_MCP_LOG,
                &theme::label("settings.ai.log"),
                &theme::label("settings.ai.logDesc"),
                vec![
                    ghost_button(&p, theme::label("settings.ai.openLogFolder"))
                        .dispatch_on(Action::OpenMcpLogFolder, cx)
                        .into_any_element(),
                    switch_control(&p, s.mcp_log, Action::ToggleMcpLog, window, cx),
                ],
            )
            .folded("mcp-log", on);

        // 访问状态 (Argus `ai_status_card`): the pill names how access
        // stands — busy while the poll is out, then on/off — and the line
        // tells the last recorded access (Argus `settings.ai.status.*`).
        let access = &self.app.mcp_access;
        let (state, tone) = match (access, on) {
            (McpAccess::Unchecked, true) if s.mcp_log => {
                (theme::label("settings.ai.state.checking"), PillTone::Busy)
            }
            (_, false) => (theme::label("settings.ai.state.off"), PillTone::Off),
            (_, true) => (theme::label("settings.ai.state.on"), PillTone::Ok),
        };
        let said = match (on, access) {
            (false, _) => theme::label("settings.ai.status.off"),
            (true, _) if !s.mcp_log => theme::label("settings.ai.status.noLog"),
            (true, McpAccess::Checked(Some(activity))) => {
                let outcome = match activity.outcome {
                    ai_access::Outcome::Allowed => theme::label("settings.ai.status.allowed"),
                    ai_access::Outcome::Denied => theme::label("settings.ai.status.denied"),
                    ai_access::Outcome::Failed => theme::label("settings.ai.status.failed"),
                };
                bangumi_core::tr!(
                    "settings.ai.status.last",
                    client = activity
                        .client
                        .clone()
                        .unwrap_or_else(|| theme::label("settings.ai.status.unknownClient")),
                    outcome = outcome,
                    time = ai_access::short_time(activity.at)
                )
            }
            (true, _) => theme::label("settings.ai.status.none"),
        };
        let status = self
            .setting_row(
                SET_AI_STATUS,
                &theme::label("settings.ai.status.title"),
                &said,
                state_pill(&p, state.clone(), tone),
            )
            .with_terms([state])
            .folded("aiAccessStatus", on);

        // 交给 AI 配置 (Argus `ai_prompt_card`): one instruction to paste
        // into a client that configures its own MCP entry.
        let prompt = bangumi_core::tr!(
            "settings.ai.prompt.text",
            program = cli.clone(),
            args = args.join(" ")
        );
        let copy_prompt = ghost_button(&p, theme::label("settings.ai.prompt.copy"))
            .icon(COPY_TEXT)
            .dispatch_on(
                Action::CopyText(prompt.clone(), bangumi_core::tr!("settings.ai.prompt.what")),
                cx,
            );
        let prompt_card = self
            .setting_row_body(
                SET_AI_PROMPT,
                &theme::label("settings.ai.prompt.title"),
                &theme::label("settings.ai.prompt.desc"),
                vec![copy_prompt.into_any_element()],
                copied_text(&p, prompt, false),
            )
            .with_terms(["MCP".to_owned()])
            .folded("aiAccessPrompt", on);

        // 客户端配置 (Argus `ai_client_card`): the command and the entry a
        // client's configuration file takes.
        let command =
            ai_access::command_line([cli.as_str()].into_iter().chain(args.iter().copied()));
        let config = ai_access::client_config(MCP_NAME, &cli, args);
        let copy_config = ghost_button(&p, theme::label("settings.ai.client.copyConfig"))
            .icon(COPY_TEXT)
            .dispatch_on(
                Action::CopyText(config, bangumi_core::tr!("settings.ai.client.config")),
                cx,
            );
        let copy_command = ghost_button(&p, theme::label("settings.ai.client.copyCommand"))
            .icon(COPY_TEXT)
            .dispatch_on(
                Action::CopyText(
                    command.clone(),
                    bangumi_core::tr!("settings.ai.client.command"),
                ),
                cx,
            );
        let client_card = self
            .setting_row_body(
                SET_AI_CLIENT,
                &theme::label("settings.ai.client.title"),
                &theme::label("settings.ai.client.desc"),
                vec![
                    copy_config.into_any_element(),
                    copy_command.into_any_element(),
                ],
                copied_text(&p, command, true),
            )
            .with_terms(["MCP".to_owned()])
            .folded("aiAccessClient", on);

        vec![master, write, log, status, prompt_card, client_card]
    }
}
