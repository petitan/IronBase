//! ACL (Access Control List) management modal

use super::render_modal_frame;
use crate::i18n::t;
use crate::theme::Theme;
use crate::widgets::{marked, Input, InputOutcome, TextInput};
use ironbase_mcp_types::responses::{
    AclDocument, AclInterface, AclPermissions, AclPrincipal, AclRule,
};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

/// ACL rule information
#[derive(Debug, Clone)]
pub struct AclRuleInfo {
    pub principal: String,
    pub permissions: String,
}

impl AclRuleInfo {
    /// The editor's form of a stored rule: `type:value` and the granted
    /// permissions (`read,write,admin`)
    pub fn from_rule(rule: &AclRule) -> Self {
        let principal = match &rule.principal {
            AclPrincipal::Interface(iface) => {
                let name = match iface {
                    AclInterface::Localhost => "localhost",
                    AclInterface::Internal => "internal",
                    AclInterface::External => "external",
                };
                format!("interface:{}", name)
            }
            AclPrincipal::ApiKey(key) => format!("apikey:{}", key),
            AclPrincipal::Ip(ip) => format!("ip:{}", ip),
            AclPrincipal::IpRange(range) => format!("iprange:{}", range),
            AclPrincipal::Anyone => PrincipalType::Anyone.as_str().to_string(),
        };
        let p = rule.permissions;
        let permissions = [(p.read, "read"), (p.write, "write"), (p.admin, "admin")]
            .iter()
            .filter(|(granted, _)| *granted)
            .map(|(_, name)| *name)
            .collect::<Vec<_>>()
            .join(",");
        // A rule granting nothing is a deny rule: the first match wins, so
        // it shuts the principal out (`acl_set` takes it as "none")
        let permissions = if permissions.is_empty() {
            "none".to_string()
        } else {
            permissions
        };
        Self {
            principal,
            permissions,
        }
    }
}

/// Collection ACL information
#[derive(Debug, Clone)]
pub struct CollectionAclInfo {
    pub collection: String,
    pub rules: Vec<AclRuleInfo>,
    pub is_builtin: bool,
    /// Stored rules the editor cannot represent losslessly (empty = editable)
    pub uneditable: Vec<String>,
}

impl CollectionAclInfo {
    /// A stored ACL (`acl_list` / `acl_get`)
    pub fn from_document(doc: &AclDocument) -> Self {
        // Builtin = what the server protects: acl_delete refuses only the
        // "_system.*" rule. A custom "*" ACL is an ordinary, editable one.
        let is_builtin = doc.collection == "_system.*";
        Self {
            collection: doc.collection.clone(),
            rules: doc.rules.iter().map(AclRuleInfo::from_rule).collect(),
            is_builtin,
            uneditable: doc.rules.iter().filter_map(uneditable_reason).collect(),
        }
    }

    /// Message for refusing to open the editor (None = the ACL is editable).
    /// Saving replaces the whole rule list, so a rule the editor cannot
    /// represent would be mangled or dropped.
    pub fn uneditable_message(&self) -> Option<String> {
        if self.uneditable.is_empty() {
            return None;
        }
        Some(t().acl_uneditable(&self.collection, &self.uneditable.join("; ")))
    }
}

/// Why the editor cannot represent a stored rule losslessly (None = it can).
///
/// The editor keeps a rule as `type:value` + read/write/admin and saves it
/// through `acl_set`, which re-parses both strings. Only a rule that comes
/// back from that round trip unchanged may be loaded: no permission set that
/// `acl_set` would normalize (write implies read, admin implies write).
fn uneditable_reason(rule: &AclRule) -> Option<String> {
    let AclPermissions { read, write, admin } = rule.permissions;
    if (read || !write) && (write || !admin) {
        None
    } else {
        Some(format!(
            "permissions read={} write={} admin={}",
            read, write, admin
        ))
    }
}

/// Principal type for ACL rules
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrincipalType {
    Interface,
    ApiKey,
    Ip,
    IpRange,
    /// Every caller; has no value
    Anyone,
}

impl PrincipalType {
    pub fn all() -> &'static [PrincipalType] {
        &[
            PrincipalType::Interface,
            PrincipalType::ApiKey,
            PrincipalType::Ip,
            PrincipalType::IpRange,
            PrincipalType::Anyone,
        ]
    }

    /// Whether the principal names someone (`anyone` names no one)
    pub fn has_value(&self) -> bool {
        *self != PrincipalType::Anyone
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            PrincipalType::Interface => "interface",
            PrincipalType::ApiKey => "apikey",
            PrincipalType::Ip => "ip",
            PrincipalType::IpRange => "iprange",
            PrincipalType::Anyone => "anyone",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            PrincipalType::Interface => PrincipalType::ApiKey,
            PrincipalType::ApiKey => PrincipalType::Ip,
            PrincipalType::Ip => PrincipalType::IpRange,
            PrincipalType::IpRange => PrincipalType::Anyone,
            PrincipalType::Anyone => PrincipalType::Interface,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            PrincipalType::Interface => PrincipalType::Anyone,
            PrincipalType::ApiKey => PrincipalType::Interface,
            PrincipalType::Ip => PrincipalType::ApiKey,
            PrincipalType::IpRange => PrincipalType::Ip,
            PrincipalType::Anyone => PrincipalType::IpRange,
        }
    }

    pub fn default_value(&self) -> &'static str {
        match self {
            PrincipalType::Interface => "internal",
            PrincipalType::ApiKey => "my_key",
            PrincipalType::Ip => "192.168.1.100",
            PrincipalType::IpRange => "192.168.1.0/24",
            PrincipalType::Anyone => "",
        }
    }
}

/// Editable rule in the editor
#[derive(Debug, Clone)]
pub struct EditRule {
    pub principal_type: PrincipalType,
    pub principal_value: String,
    pub read: bool,
    pub write: bool,
    pub admin: bool,
}

impl Default for EditRule {
    fn default() -> Self {
        Self {
            principal_type: PrincipalType::Interface,
            principal_value: "internal".to_string(),
            read: true,
            write: false,
            admin: false,
        }
    }
}

impl EditRule {
    pub fn to_json(&self) -> serde_json::Value {
        // `acl_set` parses `type:value`, also for `anyone` (empty value)
        serde_json::json!({
            "principal": format!("{}:{}", self.principal_type.as_str(), self.principal_value),
            "permissions": self.permissions_string()
        })
    }

    pub fn permissions_string(&self) -> String {
        let mut perms = Vec::new();
        if self.read {
            perms.push("read");
        }
        if self.write {
            perms.push("write");
        }
        if self.admin {
            perms.push("admin");
        }
        if perms.is_empty() {
            "none".to_string()
        } else {
            perms.join(",")
        }
    }

    pub fn display_principal(&self) -> String {
        if self.principal_type.has_value() {
            format!("{}:{}", self.principal_type.as_str(), self.principal_value)
        } else {
            self.principal_type.as_str().to_string()
        }
    }
}

/// Edit mode field focus
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditField {
    PrincipalType,
    PrincipalValue,
    PermRead,
    PermWrite,
    PermAdmin,
}

impl EditField {
    pub fn next(&self) -> Self {
        match self {
            EditField::PrincipalType => EditField::PrincipalValue,
            EditField::PrincipalValue => EditField::PermRead,
            EditField::PermRead => EditField::PermWrite,
            EditField::PermWrite => EditField::PermAdmin,
            EditField::PermAdmin => EditField::PrincipalType,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            EditField::PrincipalType => EditField::PermAdmin,
            EditField::PrincipalValue => EditField::PrincipalType,
            EditField::PermRead => EditField::PrincipalValue,
            EditField::PermWrite => EditField::PermRead,
            EditField::PermAdmin => EditField::PermWrite,
        }
    }
}

/// Modal mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AclModalMode {
    /// Listing all ACL rules by collection
    List,
    /// Viewing rules for one collection
    ViewCollection,
    /// Confirm delete
    ConfirmDelete,
    /// Editing ACL for a collection (full editor)
    Edit,
    /// Confirm save
    ConfirmSave,
    /// Confirm removing the ACLs of collections that no longer exist
    ConfirmCleanup,
}

/// ACL modal state
#[derive(Debug)]
pub struct AclState {
    /// Current mode
    pub mode: AclModalMode,
    /// List of collection ACLs
    pub acls: Vec<CollectionAclInfo>,
    /// Selected collection index
    pub selected: usize,
    /// Selected rule index (in ViewCollection mode)
    pub selected_rule: usize,
    /// Error message
    pub error: Option<String>,
    /// Success message
    pub success: Option<String>,
    /// Loading state
    pub loading: bool,
    /// Is localhost connection (can edit)
    pub is_localhost: bool,

    // === Edit mode fields ===
    /// Collection being edited
    pub edit_collection: String,
    /// Rules being edited
    pub edit_rules: Vec<EditRule>,
    /// Currently selected rule in editor (for deletion)
    pub edit_selected_rule: usize,
    /// Current rule being added/edited
    pub current_rule: EditRule,
    /// The principal value being typed (mirrored into `current_rule`)
    pub principal_input: TextInput,
    /// Current field focus in add form
    pub edit_field: EditField,
    /// Is adding a new rule (vs editing existing)
    pub is_adding_rule: bool,
}

impl Default for AclState {
    fn default() -> Self {
        Self::new()
    }
}

impl AclState {
    pub fn new() -> Self {
        Self {
            mode: AclModalMode::List,
            acls: Vec::new(),
            selected: 0,
            selected_rule: 0,
            error: None,
            success: None,
            loading: false,
            is_localhost: false,
            // Edit mode
            edit_collection: String::new(),
            edit_rules: Vec::new(),
            edit_selected_rule: 0,
            current_rule: EditRule::default(),
            principal_input: TextInput::new(EditRule::default().principal_value),
            edit_field: EditField::PrincipalType,
            is_adding_rule: false,
        }
    }

    pub fn select_next(&mut self) {
        match self.mode {
            AclModalMode::List if !self.acls.is_empty() => {
                self.selected = (self.selected + 1) % self.acls.len();
            }
            AclModalMode::ViewCollection => {
                if let Some(acl) = self.acls.get(self.selected) {
                    if !acl.rules.is_empty() {
                        self.selected_rule = (self.selected_rule + 1) % acl.rules.len();
                    }
                }
            }
            AclModalMode::Edit if !self.is_adding_rule && !self.edit_rules.is_empty() => {
                self.edit_selected_rule = (self.edit_selected_rule + 1) % self.edit_rules.len();
            }
            _ => {}
        }
    }

    pub fn select_prev(&mut self) {
        match self.mode {
            AclModalMode::List if !self.acls.is_empty() => {
                self.selected = self.selected.checked_sub(1).unwrap_or(self.acls.len() - 1);
            }
            AclModalMode::ViewCollection => {
                if let Some(acl) = self.acls.get(self.selected) {
                    if !acl.rules.is_empty() {
                        self.selected_rule = self
                            .selected_rule
                            .checked_sub(1)
                            .unwrap_or(acl.rules.len() - 1);
                    }
                }
            }
            AclModalMode::Edit if !self.is_adding_rule && !self.edit_rules.is_empty() => {
                self.edit_selected_rule = self
                    .edit_selected_rule
                    .checked_sub(1)
                    .unwrap_or(self.edit_rules.len() - 1);
            }
            _ => {}
        }
    }

    pub fn get_selected(&self) -> Option<&CollectionAclInfo> {
        self.acls.get(self.selected)
    }

    pub fn enter_collection(&mut self) {
        if self.get_selected().is_some() {
            self.mode = AclModalMode::ViewCollection;
            self.selected_rule = 0;
        }
    }

    pub fn back_to_list(&mut self) {
        self.mode = AclModalMode::List;
        self.error = None;
        self.success = None;
    }

    pub fn start_delete(&mut self) {
        if let Some(acl) = self.get_selected() {
            if !acl.is_builtin && self.is_localhost {
                self.mode = AclModalMode::ConfirmDelete;
            }
        }
    }

    pub fn cancel_delete(&mut self) {
        self.mode = AclModalMode::List;
    }

    /// Ask before `acl_cleanup` (localhost only, as every ACL change)
    pub fn start_cleanup(&mut self) {
        if self.is_localhost {
            self.mode = AclModalMode::ConfirmCleanup;
            self.error = None;
            self.success = None;
        }
    }

    /// Start editing ACL for a collection (from context menu)
    pub fn start_edit(&mut self, collection: String) {
        self.edit_collection = collection;
        self.edit_rules.clear();
        self.edit_selected_rule = 0;
        self.reset_current_rule();
        self.edit_field = EditField::PrincipalType;
        self.is_adding_rule = false;
        self.error = None;
        self.success = None;
        self.mode = AclModalMode::Edit;
    }

    /// Fill the editor with already stored rules (convert to EditRule)
    pub fn load_edit_rules(&mut self, rules: &[AclRuleInfo]) {
        self.edit_rules = rules
            .iter()
            .map(|r| {
                let (ptype, pvalue) = parse_principal(&r.principal);
                let (read, write, admin) = parse_permissions(&r.permissions);
                EditRule {
                    principal_type: ptype,
                    principal_value: pvalue,
                    read,
                    write,
                    admin,
                }
            })
            .collect();
    }

    /// Start editing existing ACL (from list)
    pub fn start_edit_existing(&mut self) {
        // Clone data before mutating
        let (collection, rules, is_builtin, uneditable) = match self.get_selected() {
            Some(acl) => (
                acl.collection.clone(),
                acl.rules.clone(),
                acl.is_builtin,
                acl.uneditable_message(),
            ),
            None => return,
        };

        if is_builtin {
            return;
        }

        // Never load a mangled copy: saving it would corrupt the stored rules
        if let Some(message) = uneditable {
            self.set_error(message);
            return;
        }

        self.edit_collection = collection;
        self.load_edit_rules(&rules);
        self.edit_selected_rule = 0;
        self.reset_current_rule();
        self.edit_field = EditField::PrincipalType;
        self.is_adding_rule = false;
        self.error = None;
        self.success = None;
        self.mode = AclModalMode::Edit;
    }

    /// Start adding a new rule
    /// A fresh rule in the add form, its value in the input
    fn reset_current_rule(&mut self) {
        self.current_rule = EditRule::default();
        self.principal_input
            .set_value(self.current_rule.principal_value.clone());
    }

    /// Edit the principal value of the rule being added
    pub fn handle_principal_input(&mut self, input: Input) -> InputOutcome {
        if self.mode != AclModalMode::Edit
            || !self.is_adding_rule
            || self.edit_field != EditField::PrincipalValue
        {
            return InputOutcome::Ignored;
        }
        let outcome = self.principal_input.apply(input);
        self.current_rule.principal_value = self.principal_input.value().to_string();
        outcome
    }

    pub fn start_add_rule(&mut self) {
        self.reset_current_rule();
        self.edit_field = EditField::PrincipalType;
        self.is_adding_rule = true;
    }

    /// Cancel adding rule
    pub fn cancel_add_rule(&mut self) {
        self.is_adding_rule = false;
    }

    /// Confirm add rule to list
    /// A rule without permissions is kept: it denies the principal
    pub fn confirm_add_rule(&mut self) {
        if self.current_rule.principal_type.has_value()
            && self.current_rule.principal_value.is_empty()
        {
            self.error = Some(t().principal_value_empty().to_string());
            return;
        }
        self.edit_rules.push(self.current_rule.clone());
        self.reset_current_rule();
        self.is_adding_rule = false;
        self.error = None;
    }

    /// Delete selected rule from edit list
    pub fn delete_selected_rule(&mut self) {
        if !self.edit_rules.is_empty() {
            self.edit_rules.remove(self.edit_selected_rule);
            if self.edit_selected_rule >= self.edit_rules.len() && !self.edit_rules.is_empty() {
                self.edit_selected_rule = self.edit_rules.len() - 1;
            }
        }
    }

    /// Navigate to next field in add form
    pub fn next_field(&mut self) {
        self.edit_field = self.edit_field.next();
        if self.edit_field == EditField::PrincipalValue
            && !self.current_rule.principal_type.has_value()
        {
            self.edit_field = self.edit_field.next();
        }
    }

    /// Navigate to prev field in add form
    pub fn prev_field(&mut self) {
        self.edit_field = self.edit_field.prev();
        if self.edit_field == EditField::PrincipalValue
            && !self.current_rule.principal_type.has_value()
        {
            self.edit_field = self.edit_field.prev();
        }
    }

    /// Toggle current permission checkbox. The boxes follow the server's
    /// hierarchy (admin implies write, write implies read), so the rule
    /// saved is the rule shown: `acl_set` would add the implied ones
    pub fn toggle_permission(&mut self) {
        let rule = &mut self.current_rule;
        match self.edit_field {
            EditField::PermRead => {
                rule.read = !rule.read;
                if !rule.read {
                    rule.write = false;
                    rule.admin = false;
                }
            }
            EditField::PermWrite => {
                rule.write = !rule.write;
                if rule.write {
                    rule.read = true;
                } else {
                    rule.admin = false;
                }
            }
            EditField::PermAdmin => {
                rule.admin = !rule.admin;
                if rule.admin {
                    rule.read = true;
                    rule.write = true;
                }
            }
            _ => {}
        }
    }

    /// Cycle principal type
    pub fn cycle_principal_type(&mut self, forward: bool) {
        if self.edit_field == EditField::PrincipalType {
            self.current_rule.principal_type = if forward {
                self.current_rule.principal_type.next()
            } else {
                self.current_rule.principal_type.prev()
            };
            // Update default value for new type
            self.current_rule.principal_value =
                self.current_rule.principal_type.default_value().to_string();
            self.principal_input
                .set_value(self.current_rule.principal_value.clone());
        }
    }

    /// Get rules as JSON array for saving
    pub fn get_rules_json(&self) -> Vec<serde_json::Value> {
        self.edit_rules.iter().map(|r| r.to_json()).collect()
    }

    /// Cancel edit mode
    pub fn cancel_edit(&mut self) {
        self.mode = AclModalMode::List;
        self.edit_rules.clear();
        self.edit_collection.clear();
        self.is_adding_rule = false;
    }

    /// Start save confirmation
    pub fn start_save(&mut self) {
        if self.edit_rules.is_empty() {
            self.error = Some(t().add_a_rule().to_string());
            return;
        }
        self.mode = AclModalMode::ConfirmSave;
    }

    /// Cancel save
    pub fn cancel_save(&mut self) {
        self.mode = AclModalMode::Edit;
    }

    pub fn set_acls(&mut self, acls: Vec<CollectionAclInfo>) {
        self.acls = acls;
        if self.selected >= self.acls.len() {
            self.selected = self.acls.len().saturating_sub(1);
        }
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.success = None;
    }

    pub fn set_success(&mut self, msg: String) {
        self.success = Some(msg);
        self.error = None;
    }
}

/// Parse principal string "type:value" into components
fn parse_principal(s: &str) -> (PrincipalType, String) {
    if s == PrincipalType::Anyone.as_str() {
        return (PrincipalType::Anyone, String::new());
    }
    if let Some((ptype, pvalue)) = s.split_once(':') {
        let principal_type = match ptype {
            "interface" => PrincipalType::Interface,
            "apikey" => PrincipalType::ApiKey,
            "ip" => PrincipalType::Ip,
            "iprange" => PrincipalType::IpRange,
            "anyone" => PrincipalType::Anyone,
            _ => PrincipalType::Interface,
        };
        (principal_type, pvalue.to_string())
    } else {
        (PrincipalType::Interface, s.to_string())
    }
}

/// Parse permissions string "read,write,admin" into bools
fn parse_permissions(s: &str) -> (bool, bool, bool) {
    let parts: Vec<&str> = s.split(',').collect();
    (
        parts.contains(&"read"),
        parts.contains(&"write"),
        parts.contains(&"admin"),
    )
}

/// Render the ACL management modal
pub fn render(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let title = match state.mode {
        AclModalMode::Edit | AclModalMode::ConfirmSave => {
            t().acl_editor_title(&state.edit_collection)
        }
        _ => t().acl_rules_title().to_string(),
    };

    let (width, height) = match state.mode {
        AclModalMode::Edit | AclModalMode::ConfirmSave => (80, 80),
        _ => (75, 70),
    };

    let inner = render_modal_frame(frame, area, &title, theme, width, height);

    match state.mode {
        AclModalMode::List => render_list_mode(frame, inner, state, theme),
        AclModalMode::ViewCollection => render_collection_mode(frame, inner, state, theme),
        AclModalMode::ConfirmDelete => render_confirm_delete_mode(frame, inner, state, theme),
        AclModalMode::ConfirmCleanup => render_confirm_cleanup_mode(frame, inner, theme),
        AclModalMode::Edit => render_edit_mode(frame, inner, state, theme),
        AclModalMode::ConfirmSave => render_confirm_save_mode(frame, inner, state, theme),
    }
}

fn render_list_mode(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Min(8),    // ACL list
        Constraint::Length(1), // Status/error
    ])
    .split(area);

    // Help text
    let mut help_spans = vec![
        Span::styled("[j/k]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_navigate())),
        Span::styled("[Enter]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_view())),
    ];

    if state.is_localhost {
        help_spans.extend([
            Span::styled("[e]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_edit())),
            Span::styled("[d]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().cmd_delete())),
            Span::styled("[c]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_acl_cleanup())),
        ]);
    }

    help_spans.extend([
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_close())),
    ]);

    let help = Paragraph::new(Line::from(help_spans))
        .style(Style::default().fg(theme.muted))
        .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(help, chunks[0]);

    // ACL list
    render_acl_list(frame, chunks[1], state, theme);

    // Status/error line
    render_status(frame, chunks[2], state, theme);
}

fn render_acl_list(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", t().label_collections()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.loading {
        let loading = Paragraph::new(t().loading()).style(Style::default().fg(theme.muted));
        frame.render_widget(loading, inner);
        return;
    }

    if state.acls.is_empty() {
        let empty = Paragraph::new(t().no_acl_rules()).style(Style::default().fg(theme.muted));
        frame.render_widget(empty, inner);
        return;
    }

    // Header
    let header_chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(inner);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            format!("{:<24}", t().label_collection()),
            Style::default().fg(theme.muted),
        ),
        Span::raw("  "),
        Span::styled(
            format!("{:<12}", t().label_rules()),
            Style::default().fg(theme.muted),
        ),
        Span::raw("  "),
        Span::styled(t().label_type(), Style::default().fg(theme.muted)),
    ]));
    frame.render_widget(header, header_chunks[0]);

    // List items
    let items: Vec<ListItem> = state
        .acls
        .iter()
        .enumerate()
        .map(|(i, acl)| {
            let is_selected = i == state.selected;
            let type_str = if acl.is_builtin {
                t().acl_builtin()
            } else {
                t().acl_custom()
            };
            let type_color = if acl.is_builtin {
                theme.muted
            } else {
                theme.accent
            };

            let line = Line::from(vec![
                Span::raw(format!("{:<24}", truncate(&acl.collection, 24))),
                Span::raw("  "),
                Span::raw(format!("{:<12}", t().rule_count(acl.rules.len()))),
                Span::raw("  "),
                Span::styled(type_str, Style::default().fg(type_color)),
            ]);

            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };

            ListItem::new(marked(is_selected, line)).style(style)
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, header_chunks[1]);
}

fn render_collection_mode(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let acl = match state.get_selected() {
        Some(a) => a,
        None => return,
    };

    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Min(8),    // Rules list
        Constraint::Length(1), // Status/error
    ])
    .split(area);

    // Help text
    let help = Paragraph::new(Line::from(vec![
        Span::styled("[j/k]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_navigate())),
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_back())),
    ]))
    .style(Style::default().fg(theme.muted));
    frame.render_widget(help, chunks[0]);

    // Rules list
    let block = Block::default()
        .title(format!(" ACL: {} ", acl.collection))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));

    let inner = block.inner(chunks[1]);
    frame.render_widget(block, chunks[1]);

    if acl.rules.is_empty() {
        let empty = Paragraph::new(t().no_rules_defined()).style(Style::default().fg(theme.muted));
        frame.render_widget(empty, inner);
    } else {
        // Header
        let header_chunks =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(inner);

        let header = Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{:<28}", t().label_principal()),
                Style::default().fg(theme.muted),
            ),
            Span::raw("  "),
            Span::styled(t().label_permissions(), Style::default().fg(theme.muted)),
        ]));
        frame.render_widget(header, header_chunks[0]);

        let items: Vec<ListItem> = acl
            .rules
            .iter()
            .enumerate()
            .map(|(i, rule)| {
                let is_selected = i == state.selected_rule;

                let line = Line::from(vec![
                    Span::raw(format!("{:<28}", truncate(&rule.principal, 28))),
                    Span::raw("  "),
                    Span::styled(&rule.permissions, Style::default().fg(theme.success)),
                ]);

                let style = if is_selected {
                    Style::default().fg(theme.bg).bg(theme.accent)
                } else {
                    Style::default().fg(theme.fg)
                };

                ListItem::new(marked(is_selected, line)).style(style)
            })
            .collect();

        let list = List::new(items);
        frame.render_widget(list, header_chunks[1]);
    }

    // Status
    render_status(frame, chunks[2], state, theme);
}

fn render_edit_mode(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Min(6),    // Rules list
        Constraint::Length(9), // Add rule form
        Constraint::Length(1), // Status
    ])
    .split(area);

    // Help text
    let help_text = if state.is_adding_rule {
        Line::from(vec![
            Span::styled("[Tab]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_next())),
            Span::styled("[Space]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_toggle())),
            Span::styled("[Enter]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_add())),
            Span::styled("[Esc]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}", t().key_cancel())),
        ])
    } else {
        Line::from(vec![
            Span::styled("[j/k]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_navigate())),
            Span::styled("[n]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_new())),
            Span::styled("[d]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().cmd_delete())),
            Span::styled("[Enter]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_save())),
            Span::styled("[Esc]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}", t().key_cancel())),
        ])
    };
    let help = Paragraph::new(help_text).style(Style::default().fg(theme.muted));
    frame.render_widget(help, chunks[0]);

    // Rules list
    render_edit_rules_list(frame, chunks[1], state, theme);

    // Add rule form
    render_add_rule_form(frame, chunks[2], state, theme);

    // Status
    render_status(frame, chunks[3], state, theme);
}

fn render_edit_rules_list(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let block = Block::default()
        .title(t().rules_title(state.edit_rules.len()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(if state.is_adding_rule {
            Style::default().fg(theme.muted)
        } else {
            Style::default().fg(theme.accent)
        });

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.edit_rules.is_empty() {
        let empty = Paragraph::new(t().no_rules_yet()).style(Style::default().fg(theme.muted));
        frame.render_widget(empty, inner);
        return;
    }

    // Header + list
    let list_chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(inner);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            format!("{:<28}", t().label_principal()),
            Style::default().fg(theme.muted),
        ),
        Span::raw("  "),
        Span::styled(t().label_permissions(), Style::default().fg(theme.muted)),
    ]));
    frame.render_widget(header, list_chunks[0]);

    let items: Vec<ListItem> = state
        .edit_rules
        .iter()
        .enumerate()
        .map(|(i, rule)| {
            let is_selected = i == state.edit_selected_rule && !state.is_adding_rule;

            let line = Line::from(vec![
                Span::raw(format!("{:<28}", truncate(&rule.display_principal(), 28))),
                Span::raw("  "),
                Span::styled(
                    rule.permissions_string(),
                    Style::default().fg(theme.success),
                ),
            ]);

            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };

            ListItem::new(marked(is_selected, line)).style(style)
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, list_chunks[1]);
}

fn render_add_rule_form(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", t().add_rule_title()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(if state.is_adding_rule {
            Style::default().fg(theme.accent)
        } else {
            Style::default().fg(theme.muted)
        });

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let form_chunks = Layout::vertical([
        Constraint::Length(1), // Principal type
        Constraint::Length(1), // Spacer
        Constraint::Length(1), // Principal value
        Constraint::Length(1), // Spacer
        Constraint::Length(1), // Permissions
        Constraint::Min(1),    // Spacer
    ])
    .split(inner);

    let is_active = state.is_adding_rule;

    // Principal type selector
    let type_style = if is_active && state.edit_field == EditField::PrincipalType {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(if is_active { theme.fg } else { theme.muted })
    };
    let type_indicator = if is_active && state.edit_field == EditField::PrincipalType {
        ">"
    } else {
        " "
    };
    let type_line = Line::from(vec![
        Span::raw(type_indicator),
        Span::styled(format!(" {}: ", t().label_type()), type_style),
        Span::styled(
            format!("< {} >", state.current_rule.principal_type.as_str()),
            type_style,
        ),
        Span::styled(
            format!("  {}", t().change_hint()),
            Style::default().fg(theme.muted),
        ),
    ]);
    frame.render_widget(Paragraph::new(type_line), form_chunks[0]);

    // Principal value
    let value_style = if is_active && state.edit_field == EditField::PrincipalValue {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(if is_active { theme.fg } else { theme.muted })
    };
    let value_indicator = if is_active && state.edit_field == EditField::PrincipalValue {
        ">"
    } else {
        " "
    };
    let label = Line::from(vec![
        Span::raw(value_indicator),
        Span::styled(format!(" {}: ", t().label_value()), value_style),
    ]);
    state.principal_input.render_labeled(
        frame,
        form_chunks[2],
        label,
        value_style,
        is_active && state.edit_field == EditField::PrincipalValue,
    );

    // Permissions checkboxes
    let perm_chunks = Layout::horizontal([
        Constraint::Length(18),
        Constraint::Length(18),
        Constraint::Length(18),
    ])
    .split(form_chunks[4]);

    let read_style = if is_active && state.edit_field == EditField::PermRead {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(if is_active { theme.fg } else { theme.muted })
    };
    let read_check = if state.current_rule.read {
        "[x]"
    } else {
        "[ ]"
    };
    let read_indicator = if is_active && state.edit_field == EditField::PermRead {
        ">"
    } else {
        " "
    };
    frame.render_widget(
        Paragraph::new(format!(
            "{} {} {}",
            read_indicator,
            read_check,
            t().perm_read()
        ))
        .style(read_style),
        perm_chunks[0],
    );

    let write_style = if is_active && state.edit_field == EditField::PermWrite {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(if is_active { theme.fg } else { theme.muted })
    };
    let write_check = if state.current_rule.write {
        "[x]"
    } else {
        "[ ]"
    };
    let write_indicator = if is_active && state.edit_field == EditField::PermWrite {
        ">"
    } else {
        " "
    };
    frame.render_widget(
        Paragraph::new(format!(
            "{} {} {}",
            write_indicator,
            write_check,
            t().perm_write()
        ))
        .style(write_style),
        perm_chunks[1],
    );

    let admin_style = if is_active && state.edit_field == EditField::PermAdmin {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(if is_active { theme.fg } else { theme.muted })
    };
    let admin_check = if state.current_rule.admin {
        "[x]"
    } else {
        "[ ]"
    };
    let admin_indicator = if is_active && state.edit_field == EditField::PermAdmin {
        ">"
    } else {
        " "
    };
    frame.render_widget(
        Paragraph::new(format!(
            "{} {} {}",
            admin_indicator,
            admin_check,
            t().perm_admin()
        ))
        .style(admin_style),
        perm_chunks[2],
    );
}

fn render_confirm_delete_mode(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(3), // Message
        Constraint::Length(2), // Buttons
        Constraint::Min(1),    // Spacer
    ])
    .split(area);

    let collection = state
        .get_selected()
        .map(|a| a.collection.as_str())
        .unwrap_or("?");

    let message = Paragraph::new(t().confirm_delete_acl(collection))
        .style(Style::default().fg(theme.warning))
        .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(message, chunks[0]);

    let buttons = Paragraph::new(Line::from(vec![
        Span::styled("[y]", Style::default().fg(theme.error)),
        Span::raw(format!(" {}  ", t().yes())),
        Span::styled("[n/Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().no())),
    ]));
    frame.render_widget(buttons, chunks[1]);
}

fn render_confirm_cleanup_mode(frame: &mut Frame, area: Rect, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(3), // Message
        Constraint::Length(2), // Buttons
        Constraint::Min(1),    // Spacer
    ])
    .split(area);

    let message = Paragraph::new(t().confirm_acl_cleanup())
        .style(Style::default().fg(theme.warning))
        .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(message, chunks[0]);

    let buttons = Paragraph::new(Line::from(vec![
        Span::styled("[y]", Style::default().fg(theme.error)),
        Span::raw(format!(" {}  ", t().yes())),
        Span::styled("[n/Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().no())),
    ]));
    frame.render_widget(buttons, chunks[1]);
}

fn render_confirm_save_mode(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(4), // Message
        Constraint::Length(2), // Buttons
        Constraint::Min(1),    // Spacer
    ])
    .split(area);

    let message =
        Paragraph::new(t().confirm_save_acl(&state.edit_collection, state.edit_rules.len()))
            .style(Style::default().fg(theme.fg))
            .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(message, chunks[0]);

    let buttons = Paragraph::new(Line::from(vec![
        Span::styled("[y]", Style::default().fg(theme.success)),
        Span::raw(format!(" {}  ", t().key_save())),
        Span::styled("[n/Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_cancel())),
    ]));
    frame.render_widget(buttons, chunks[1]);
}

fn render_status(frame: &mut Frame, area: Rect, state: &AclState, theme: &Theme) {
    let status = if let Some(ref err) = state.error {
        Paragraph::new(err.as_str()).style(Style::default().fg(theme.error))
    } else if let Some(ref success) = state.success {
        Paragraph::new(success.as_str()).style(Style::default().fg(theme.success))
    } else if !state.is_localhost {
        Paragraph::new(t().acl_read_only()).style(Style::default().fg(theme.warning))
    } else {
        Paragraph::new("").style(Style::default().fg(theme.muted))
    };
    frame.render_widget(status, area);
}

fn truncate(s: &str, max_len: usize) -> String {
    let char_count = s.chars().count();
    if char_count <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len.saturating_sub(3)).collect();
        format!("{}...", truncated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A stored ACL document of the server's shape
    fn document(collection: &str, rules: serde_json::Value) -> CollectionAclInfo {
        let doc: AclDocument =
            serde_json::from_value(json!({"_id": 1, "collection": collection, "rules": rules}))
                .unwrap();
        CollectionAclInfo::from_document(&doc)
    }

    /// Shift+P editor: the rules stored on the server must be in the editor,
    /// otherwise saving (acl_set replaces the whole list) drops them.
    #[test]
    fn test_load_edit_rules_keeps_existing_rules() {
        let info = document(
            "users",
            json!([
                {
                    "principal": {"type": "apikey", "value": "abc"},
                    "permissions": {"read": true, "write": true, "admin": false}
                },
                {
                    "principal": {"type": "iprange", "value": "10.0.0.0/8"},
                    "permissions": {"read": true, "write": false, "admin": false}
                }
            ]),
        );

        let mut state = AclState::new();
        state.start_edit("users".to_string());
        state.load_edit_rules(&info.rules);

        assert_eq!(
            state.get_rules_json(),
            vec![
                json!({"principal": "apikey:abc", "permissions": "read,write"}),
                json!({"principal": "iprange:10.0.0.0/8", "permissions": "read"}),
            ]
        );
    }

    /// What `acl_set` stores for a rule sent by the editor - mirrors
    /// `Principal::parse` + `Permissions::parse` in mcp-server/src/acl.rs
    fn server_stored_form(rule: &serde_json::Value) -> serde_json::Value {
        let principal = rule["principal"].as_str().unwrap();
        let (ptype, pvalue) = principal.split_once(':').unwrap();
        let (mut read, mut write, mut admin) = (false, false, false);
        let perms = rule["permissions"].as_str().unwrap().to_lowercase();
        if perms != "deny" && perms != "none" {
            for part in perms.split(',') {
                match part.trim() {
                    "read" => read = true,
                    "write" => (read, write) = (true, true),
                    "admin" | "all" => (read, write, admin) = (true, true, true),
                    _ => {}
                }
            }
        }
        // `anyone` is a unit variant: stored without a value
        let principal = if ptype == "anyone" {
            json!({"type": ptype})
        } else {
            json!({"type": ptype, "value": pvalue})
        };
        json!({
            "principal": principal,
            "permissions": {"read": read, "write": write, "admin": admin}
        })
    }

    fn acl_doc(rules: serde_json::Value) -> CollectionAclInfo {
        document("users", rules)
    }

    /// Every rule the editor accepts must be saved back as exactly the JSON
    /// it was loaded from
    #[test]
    fn test_accepted_rules_round_trip_exactly() {
        let principals = [
            json!({"type": "interface", "value": "localhost"}),
            json!({"type": "interface", "value": "internal"}),
            json!({"type": "apikey", "value": "sk:with:colons"}),
            json!({"type": "apikey", "value": ""}),
            json!({"type": "ip", "value": "192.168.1.100"}),
            json!({"type": "ip", "value": "::1"}),
            json!({"type": "iprange", "value": "10.0.0.0/8"}),
            json!({"type": "anyone"}),
        ];
        let permissions = [
            json!({"read": false, "write": false, "admin": false}),
            json!({"read": true, "write": false, "admin": false}),
            json!({"read": true, "write": true, "admin": false}),
            json!({"read": true, "write": true, "admin": true}),
        ];
        let mut stored = Vec::new();
        for principal in &principals {
            for perms in &permissions {
                stored.push(json!({"principal": principal, "permissions": perms}));
            }
        }

        let info = acl_doc(json!(stored));
        assert_eq!(info.uneditable, Vec::<String>::new());
        assert_eq!(info.uneditable_message(), None);

        let mut state = AclState::new();
        state.start_edit("users".to_string());
        state.load_edit_rules(&info.rules);
        let saved: Vec<_> = state
            .get_rules_json()
            .iter()
            .map(server_stored_form)
            .collect();
        assert_eq!(saved, stored);
    }

    /// Rules that would not survive the editor are detected one by one
    #[test]
    fn test_unrepresentable_rules_are_detected() {
        let ok_principal = json!({"type": "apikey", "value": "abc"});
        let unrepresentable = [
            // acl_set would add the implied permissions
            json!({"principal": ok_principal,
                   "permissions": {"read": false, "write": true, "admin": false}}),
            json!({"principal": ok_principal,
                   "permissions": {"read": true, "write": false, "admin": true}}),
        ];
        for rule in &unrepresentable {
            let rule: AclRule = serde_json::from_value(rule.clone()).unwrap();
            assert!(uneditable_reason(&rule).is_some(), "accepted: {:?}", rule);
        }
    }

    /// A rule of another shape is not an ACL rule at all: the typed
    /// `acl_get` / `acl_list` answer is refused, it never reaches the editor
    #[test]
    fn test_malformed_rules_do_not_parse() {
        let ok_perms = json!({"read": true, "write": false, "admin": false});
        for rule in [
            json!({"principal": {"type": "group", "value": "x"}, "permissions": ok_perms}),
            json!({"principal": {"type": "apikey", "value": 42}, "permissions": ok_perms}),
            json!({"principal": "apikey:abc", "permissions": ok_perms}),
            json!({"permissions": ok_perms}),
            json!({"principal": {"type": "apikey", "value": "abc"}, "permissions": {"read": true}}),
            json!({"principal": {"type": "apikey", "value": "abc"}, "permissions": "read"}),
        ] {
            assert!(
                serde_json::from_value::<AclRule>(rule.clone()).is_err(),
                "parsed: {}",
                rule
            );
        }
    }

    /// The list editor refuses an ACL it would mangle (`acl_set` would turn
    /// write-without-read into read+write) and says why
    #[test]
    fn test_editor_refuses_acl_with_unrepresentable_rule() {
        let info = acl_doc(json!([
            {
                "principal": {"type": "apikey", "value": "abc"},
                "permissions": {"read": true, "write": true, "admin": false}
            },
            {
                "principal": {"type": "anyone"},
                "permissions": {"read": false, "write": true, "admin": false}
            }
        ]));
        let message = info.uneditable_message().unwrap();
        assert!(message.contains("amelyet ez a szerkesztő még nem tud szerkeszteni"));
        assert!(message.contains("write=true"));

        let mut state = AclState::new();
        state.is_localhost = true;
        state.set_acls(vec![info]);
        state.start_edit_existing();
        assert_eq!(state.mode, AclModalMode::List);
        assert!(state.edit_rules.is_empty());
        assert_eq!(state.error, Some(message));
    }

    /// Only the server-protected "_system.*" rule is builtin; a custom "*"
    /// ACL can be edited and deleted
    #[test]
    fn test_custom_wildcard_acl_is_not_builtin() {
        let wildcard = document(
            "*",
            json!([{
                "principal": {"type": "interface", "value": "internal"},
                "permissions": {"read": true, "write": false, "admin": false}
            }]),
        );
        assert!(!wildcard.is_builtin);

        let mut state = AclState::new();
        state.is_localhost = true;
        state.set_acls(vec![wildcard]);
        state.start_edit_existing();
        assert_eq!(state.mode, AclModalMode::Edit);
        assert_eq!(state.edit_collection, "*");
        assert_eq!(state.edit_rules.len(), 1);

        let system = document("_system.*", json!([]));
        assert!(system.is_builtin);
    }
}
