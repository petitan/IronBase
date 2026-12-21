//! Server Info modal - MCP server information display

use super::render_modal_frame;
use crate::i18n::{t, ToolCategory};
use crate::theme::Theme;
use ironbase_mcp_types::responses::{DbStatsResponse, DbStatsServer, JobInfo};
use ratatui::prelude::*;
use ratatui::widgets::Paragraph;
use serde_json::Value;

/// Server info state - cached data from MCP server
#[derive(Debug, Clone, Default)]
pub struct ServerInfoState {
    /// Database statistics
    pub db_stats: Option<DbStatsResponse>,
    /// List of available tools
    pub tools: Vec<ToolInfo>,
    /// List of available prompts
    pub prompts: Vec<PromptInfo>,
    /// Total lines for scroll calculation
    pub total_lines: usize,
    /// Loading state
    pub loading: bool,
    /// Error message if loading failed
    pub error: Option<String>,
    /// The last maintenance action's outcome (checkpoint, compaction)
    pub maintenance: Option<MaintenanceNotice>,
    /// The compaction job started here, as last asked for
    pub compact_job: Option<JobInfo>,
}

/// The outcome of a maintenance action in the server info modal
#[derive(Debug, Clone, PartialEq)]
pub enum MaintenanceNotice {
    Done(String),
    Failed(String),
}

/// Tool information
#[derive(Debug, Clone)]
pub struct ToolInfo {
    pub name: String,
    pub title: Option<String>,
    #[allow(dead_code)]
    pub description: Option<String>,
}

/// Prompt information
#[derive(Debug, Clone)]
pub struct PromptInfo {
    pub name: String,
    pub description: Option<String>,
}

impl ServerInfoState {
    pub fn new() -> Self {
        Self {
            loading: true,
            ..Default::default()
        }
    }

    /// Update with data from MCP server
    pub fn update(&mut self, db_stats: DbStatsResponse, tools: Vec<Value>, prompts: Vec<Value>) {
        self.db_stats = Some(db_stats);

        // Parse tools
        self.tools = tools
            .into_iter()
            .map(|t| ToolInfo {
                name: t
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                title: t
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                description: t
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            })
            .collect();

        // Parse prompts
        self.prompts = prompts
            .into_iter()
            .map(|p| PromptInfo {
                name: p
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                description: p
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            })
            .collect();

        // Calculate total lines
        self.total_lines = self.calculate_total_lines();
        self.loading = false;
        self.error = None;
    }

    /// Set error state
    pub fn set_error(&mut self, error: String) {
        self.loading = false;
        self.error = Some(error);
    }

    fn calculate_total_lines(&self) -> usize {
        let mut lines = 0;

        // Header + DB stats section
        lines += 10; // Header, separator, db info lines

        // Maintenance section: header, blank, storage, keys, job, notice
        lines += 6;

        // Tools section
        lines += 3; // Header
        lines += self.tools.len();

        // Prompts section
        lines += 3; // Header
        lines += self.prompts.len();

        // Footer
        lines += 2;

        lines
    }
}

/// Render the server info modal
pub fn render(
    frame: &mut Frame,
    area: Rect,
    state: &ServerInfoState,
    scroll: usize,
    theme: &Theme,
) {
    let inner = render_modal_frame(frame, area, t().server_info_title(), theme, 70, 80);

    if state.loading {
        let loading = Paragraph::new(t().loading()).style(Style::default().fg(theme.fg));
        frame.render_widget(loading, inner);
        return;
    }

    if let Some(ref error) = state.error {
        let error_text = Paragraph::new(t().error(error)).style(Style::default().fg(theme.error));
        frame.render_widget(error_text, inner);
        return;
    }

    let mut lines: Vec<Line> = Vec::new();

    // === Database Info Section ===
    lines.push(Line::from(Span::styled(
        t().database_info(),
        Style::default().fg(theme.accent).bold(),
    )));
    lines.push(Line::from(""));

    if let Some(ref response) = state.db_stats {
        // Labels in a 20-column field, so the values line up in any language
        let row = |label: &str, value: String| {
            Line::from(vec![
                Span::styled(
                    format!("{:<20}", format!("{label}:")),
                    Style::default().fg(theme.accent),
                ),
                Span::raw(value),
            ])
        };

        // Server info section (an HTTP server; a stdio server has no address)
        if let DbStatsServer::Http {
            protocol,
            host,
            port,
            require_api_key,
            ..
        } = &response.server
        {
            lines.push(row(
                t().label_server(),
                format!("{}://{}:{}", protocol, host, port),
            ));
            lines.push(row(
                t().label_api_key(),
                if *require_api_key {
                    t().api_key_required()
                } else {
                    t().api_key_not_required()
                }
                .to_string(),
            ));
        }

        // Database info section
        let stats = &response.stats;
        lines.push(row(t().label_database(), stats.database.path.clone()));
        lines.push(row(t().label_file_size(), stats.database.file_size.clone()));

        // Summary section
        let summary = &stats.summary;
        lines.push(row(
            t().label_collection_count(),
            summary.collection_count.to_string(),
        ));
        lines.push(row(
            t().label_total_documents(),
            summary.total_documents.to_string(),
        ));
        lines.push(row(
            t().label_total_indexes(),
            summary.total_btree_indexes.to_string(),
        ));
        lines.push(row(
            // The engine's index list already contains the vector indexes:
            // this line is a breakdown of the total above, not an addition
            &format!("  {}", t().label_of_which_vector()),
            t().vector_index_summary(summary.total_vector_indexes, summary.total_vectors),
        ));

        // Collection names
        let names: Vec<&str> = stats.collections.iter().map(|c| c.name.as_str()).collect();
        if !names.is_empty() {
            lines.push(row(t().label_collections(), names.join(", ")));
        }
    }

    lines.push(Line::from(""));

    // === Maintenance Section ===
    lines.push(Line::from(Span::styled(
        t().maintenance_title(),
        Style::default().fg(theme.accent).bold(),
    )));
    if let Some(ref response) = state.db_stats {
        let wastage = &response.storage_wastage;
        lines.push(Line::from(Span::raw(t().storage_wastage(
            wastage.file_size_mb,
            wastage.estimated_live_mb,
            &wastage.bloat_ratio,
            wastage.dead_writes,
        ))));
    }
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme.accent));
    lines.push(Line::from(vec![
        key("[p]"),
        Span::raw(" checkpoint  "),
        key("[c]"),
        Span::raw(" compact  "),
        key("[r]"),
        Span::raw(format!(" {}", t().key_refresh())),
    ]));
    if let Some(ref job) = state.compact_job {
        lines.push(Line::from(Span::raw(format!(
            "  {}",
            crate::modals::rag::job_line(job)
        ))));
    }
    match &state.maintenance {
        Some(MaintenanceNotice::Done(text)) => lines.push(Line::from(Span::styled(
            text.clone(),
            Style::default().fg(theme.success),
        ))),
        Some(MaintenanceNotice::Failed(text)) => lines.push(Line::from(Span::styled(
            text.clone(),
            Style::default().fg(theme.error),
        ))),
        None => {}
    }
    lines.push(Line::from(""));

    // === MCP Tools Section ===
    lines.push(Line::from(Span::styled(
        t().available_tools(state.tools.len()),
        Style::default().fg(theme.accent).bold(),
    )));
    lines.push(Line::from(""));

    // Group tools by category (based on name prefix)
    let categories = vec![
        ("db_", ToolCategory::Database),
        ("collection_", ToolCategory::Collections),
        ("find", ToolCategory::Query),
        ("insert", ToolCategory::Insert),
        ("update", ToolCategory::Update),
        ("delete", ToolCategory::Delete),
        ("count", ToolCategory::Count),
        ("aggregate", ToolCategory::Aggregate),
        ("index_", ToolCategory::Indexes),
        ("schema_", ToolCategory::Schema),
        ("script_", ToolCategory::Scripts),
        ("fuzzy_", ToolCategory::Fuzzy),
    ];

    // First, show categorized tools
    let mut shown_tools: std::collections::HashSet<&str> = std::collections::HashSet::new();

    for (prefix, category) in &categories {
        let category_tools: Vec<&ToolInfo> = state
            .tools
            .iter()
            .filter(|t| t.name.starts_with(prefix))
            .collect();

        if !category_tools.is_empty() {
            lines.push(Line::from(Span::styled(
                format!("  {} ", t().tool_category(*category)),
                Style::default().fg(theme.secondary).italic(),
            )));

            for tool in category_tools {
                shown_tools.insert(&tool.name);
                let title = tool.title.as_deref().unwrap_or(&tool.name);
                lines.push(Line::from(vec![
                    Span::styled("    ", Style::default()),
                    Span::styled(&tool.name, Style::default().fg(theme.accent)),
                    Span::raw(" - "),
                    Span::raw(title),
                ]));
            }
        }
    }

    // Show remaining (uncategorized) tools
    let remaining: Vec<&ToolInfo> = state
        .tools
        .iter()
        .filter(|t| !shown_tools.contains(t.name.as_str()))
        .collect();

    if !remaining.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("  {} ", t().tool_category(ToolCategory::Other)),
            Style::default().fg(theme.secondary).italic(),
        )));
        for tool in remaining {
            let title = tool.title.as_deref().unwrap_or(&tool.name);
            lines.push(Line::from(vec![
                Span::styled("    ", Style::default()),
                Span::styled(&tool.name, Style::default().fg(theme.accent)),
                Span::raw(" - "),
                Span::raw(title),
            ]));
        }
    }

    lines.push(Line::from(""));

    // === MCP Prompts Section ===
    lines.push(Line::from(Span::styled(
        t().available_prompts(state.prompts.len()),
        Style::default().fg(theme.accent).bold(),
    )));
    lines.push(Line::from(""));

    for prompt in &state.prompts {
        let desc = prompt
            .description
            .as_deref()
            .unwrap_or(t().no_description());
        // Truncate description if too long
        let desc_truncated = if desc.chars().count() > 50 {
            format!("{}...", desc.chars().take(47).collect::<String>())
        } else {
            desc.to_string()
        };

        lines.push(Line::from(vec![
            Span::styled("  ", Style::default()),
            Span::styled(&prompt.name, Style::default().fg(theme.accent)),
            Span::raw(" - "),
            Span::raw(desc_truncated),
        ]));
    }

    lines.push(Line::from(""));

    // === Footer ===
    lines.push(Line::from(Span::styled(
        t().protocol_version("2024-11-05"),
        Style::default().fg(theme.secondary).italic(),
    )));

    let content = Paragraph::new(lines)
        .style(Style::default().fg(theme.fg))
        .scroll((scroll as u16, 0));

    frame.render_widget(content, inner);
}
