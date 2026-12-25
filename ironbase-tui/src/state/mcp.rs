//! MCP resources and prompts browser state (`resources/list`,
//! `resources/read`, `prompts/list`, `prompts/get`)

use crate::widgets::{Input, InputOutcome, TextInput};
pub use ironbase_mcp_types::protocol::{
    Prompt, PromptsGetResponse, Resource, ResourcesReadResponse,
};
use std::collections::BTreeMap;

/// Which list the browser shows
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum McpTab {
    #[default]
    Resources,
    Prompts,
}

/// What the browser shows
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum McpView {
    #[default]
    List,
    /// Typing the selected prompt's arguments
    Arguments,
    /// A resource's or a prompt's text
    Content,
}

/// The MCP browser modal's state
#[derive(Debug, Clone, Default)]
pub struct McpBrowserState {
    pub tab: McpTab,
    pub view: McpView,
    pub resources: Vec<Resource>,
    pub prompts: Vec<Prompt>,
    pub resource_selected: usize,
    pub prompt_selected: usize,
    /// One input per argument of the selected prompt, in its order
    pub arguments: Vec<TextInput>,
    pub argument_focus: usize,
    /// What the content view shows: its title and text
    pub content_title: String,
    pub content: String,
    /// First line of the content shown
    pub scroll: u16,
    pub error: Option<String>,
    pub success: Option<String>,
    /// The lists were loaded at least once
    pub loaded: bool,
}

impl McpBrowserState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Show fresh lists; each selection stays on the same item while it is listed
    pub fn set_lists(&mut self, resources: Vec<Resource>, prompts: Vec<Prompt>) {
        let resource = self.selected_resource().map(|r| r.uri.clone());
        let prompt = self.selected_prompt().map(|p| p.name.clone());
        self.resources = resources;
        self.prompts = prompts;
        self.resource_selected = resource
            .and_then(|uri| self.resources.iter().position(|r| r.uri == uri))
            .unwrap_or(0)
            .min(self.resources.len().saturating_sub(1));
        self.prompt_selected = prompt
            .and_then(|name| self.prompts.iter().position(|p| p.name == name))
            .unwrap_or(0)
            .min(self.prompts.len().saturating_sub(1));
        self.loaded = true;
    }

    pub fn selected_resource(&self) -> Option<&Resource> {
        self.resources.get(self.resource_selected)
    }

    pub fn selected_prompt(&self) -> Option<&Prompt> {
        self.prompts.get(self.prompt_selected)
    }

    pub fn switch_tab(&mut self) {
        self.tab = match self.tab {
            McpTab::Resources => McpTab::Prompts,
            McpTab::Prompts => McpTab::Resources,
        };
        self.clear_messages();
    }

    fn list_len(&self) -> usize {
        match self.tab {
            McpTab::Resources => self.resources.len(),
            McpTab::Prompts => self.prompts.len(),
        }
    }

    fn selected_mut(&mut self) -> &mut usize {
        match self.tab {
            McpTab::Resources => &mut self.resource_selected,
            McpTab::Prompts => &mut self.prompt_selected,
        }
    }

    pub fn select_next(&mut self) {
        let len = self.list_len();
        if len > 0 {
            let selected = self.selected_mut();
            *selected = (*selected + 1) % len;
        }
    }

    pub fn select_prev(&mut self) {
        let len = self.list_len();
        if len > 0 {
            let selected = self.selected_mut();
            *selected = selected.checked_sub(1).unwrap_or(len - 1);
        }
    }

    /// Start typing the selected prompt's arguments (one empty input each)
    pub fn start_arguments(&mut self) {
        let count = self.selected_prompt().map_or(0, |p| p.arguments.len());
        self.arguments = vec![TextInput::default(); count];
        self.argument_focus = 0;
        self.view = McpView::Arguments;
        self.clear_messages();
    }

    pub fn focus_next_argument(&mut self) {
        if !self.arguments.is_empty() {
            self.argument_focus = (self.argument_focus + 1) % self.arguments.len();
        }
    }

    pub fn focus_prev_argument(&mut self) {
        if !self.arguments.is_empty() {
            self.argument_focus = self
                .argument_focus
                .checked_sub(1)
                .unwrap_or(self.arguments.len() - 1);
        }
    }

    /// The typed arguments, by name; an empty one is left out. `Err` names
    /// the first required argument left empty.
    pub fn argument_values(&self) -> Result<BTreeMap<String, String>, String> {
        let Some(prompt) = self.selected_prompt() else {
            return Ok(BTreeMap::new());
        };
        let mut values = BTreeMap::new();
        for (argument, input) in prompt.arguments.iter().zip(&self.arguments) {
            let value = input.value().trim();
            if value.is_empty() {
                if argument.required {
                    return Err(argument.name.clone());
                }
                continue;
            }
            values.insert(argument.name.clone(), value.to_string());
        }
        Ok(values)
    }

    /// Show a resource's text parts, one after the other
    pub fn show_resource(&mut self, uri: &str, response: ResourcesReadResponse) {
        let texts: Vec<String> = response
            .contents
            .into_iter()
            .filter_map(|content| content.text)
            .collect();
        self.show_content(uri.to_string(), texts.join("\n\n"));
    }

    /// Show a prompt's messages, each under its role
    pub fn show_prompt(&mut self, name: &str, response: PromptsGetResponse) {
        let mut parts: Vec<String> = Vec::new();
        if let Some(description) = response.description {
            parts.push(description);
        }
        for message in response.messages {
            parts.push(format!("[{}]\n{}", message.role, message.content.text));
        }
        self.show_content(name.to_string(), parts.join("\n\n"));
    }

    fn show_content(&mut self, title: String, text: String) {
        self.content_title = title;
        self.content = text;
        self.scroll = 0;
        self.view = McpView::Content;
        self.clear_messages();
    }

    /// Scroll the content by `delta` lines, within its lines
    pub fn scroll_by(&mut self, delta: i32) {
        let last = self.content.lines().count().saturating_sub(1) as i64;
        let scroll = (self.scroll as i64 + delta as i64).clamp(0, last.max(0));
        self.scroll = u16::try_from(scroll).unwrap_or(u16::MAX);
    }

    pub fn scroll_to_end(&mut self) {
        self.scroll_by(i32::MAX);
    }

    /// Back to the list (the message of what happened stays)
    pub fn back_to_list(&mut self) {
        self.view = McpView::List;
        self.arguments.clear();
    }

    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        if self.view != McpView::Arguments {
            return InputOutcome::Ignored;
        }
        let Some(field) = self.arguments.get_mut(self.argument_focus) else {
            return InputOutcome::Ignored;
        };
        let outcome = field.apply(input);
        if outcome == InputOutcome::Changed {
            self.error = None;
        }
        outcome
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.success = None;
    }

    pub fn set_success(&mut self, message: String) {
        self.success = Some(message);
        self.error = None;
    }

    fn clear_messages(&mut self) {
        self.error = None;
        self.success = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironbase_mcp_types::protocol::{
        PromptArgument, PromptContent, PromptMessage, ResourceContent,
    };

    fn resource(uri: &str) -> Resource {
        Resource {
            uri: uri.to_string(),
            name: uri.to_string(),
            description: None,
            mime_type: None,
        }
    }

    fn prompt(name: &str, arguments: &[(&str, bool)]) -> Prompt {
        Prompt {
            name: name.to_string(),
            description: None,
            arguments: arguments
                .iter()
                .map(|(n, required)| PromptArgument {
                    name: n.to_string(),
                    description: None,
                    required: *required,
                })
                .collect(),
        }
    }

    #[test]
    fn test_selection_follows_the_item_across_a_reload() {
        let mut state = McpBrowserState::new();
        state.set_lists(
            vec![resource("ironbase://a"), resource("ironbase://b")],
            vec![prompt("p1", &[]), prompt("p2", &[])],
        );
        state.select_next();
        assert_eq!(state.selected_resource().unwrap().uri, "ironbase://b");
        state.switch_tab();
        state.select_prev();
        assert_eq!(state.selected_prompt().unwrap().name, "p2");

        state.set_lists(
            vec![resource("ironbase://0"), resource("ironbase://b")],
            vec![prompt("p2", &[])],
        );
        assert_eq!(state.selected_resource().unwrap().uri, "ironbase://b");
        assert_eq!(state.selected_prompt().unwrap().name, "p2");

        state.set_lists(vec![], vec![]);
        assert_eq!(state.resource_selected, 0);
        state.select_next();
        assert_eq!(state.prompt_selected, 0);
    }

    #[test]
    fn test_argument_values_skip_empty_and_name_a_missing_required_one() {
        let mut state = McpBrowserState::new();
        state.set_lists(
            vec![],
            vec![prompt("p", &[("collection", true), ("sample_size", false)])],
        );
        state.start_arguments();
        assert_eq!(state.arguments.len(), 2);
        assert_eq!(state.argument_values(), Err("collection".to_string()));

        state.arguments[0].insert_str(" users ");
        let values = state.argument_values().unwrap();
        assert_eq!(values.len(), 1);
        assert_eq!(values["collection"], "users");

        state.arguments[1].insert_str("5");
        assert_eq!(state.argument_values().unwrap()["sample_size"], "5");
    }

    #[test]
    fn test_content_shows_every_text_part_and_scrolls_within_it() {
        let mut state = McpBrowserState::new();
        state.show_resource(
            "ironbase://x",
            ResourcesReadResponse {
                contents: vec![
                    ResourceContent {
                        uri: "ironbase://x".into(),
                        mime_type: None,
                        text: Some("a\nb".into()),
                    },
                    ResourceContent {
                        uri: "ironbase://x".into(),
                        mime_type: None,
                        text: Some("c".into()),
                    },
                ],
            },
        );
        assert_eq!(state.view, McpView::Content);
        assert_eq!(state.content, "a\nb\n\nc");
        state.scroll_by(-3);
        assert_eq!(state.scroll, 0);
        state.scroll_to_end();
        assert_eq!(state.scroll, 3);
        state.scroll_by(1);
        assert_eq!(state.scroll, 3);

        state.show_prompt(
            "p",
            PromptsGetResponse {
                description: Some("d".into()),
                messages: vec![PromptMessage {
                    role: "user".into(),
                    content: PromptContent {
                        kind: "text".into(),
                        text: "hi".into(),
                    },
                }],
            },
        );
        assert_eq!(state.content, "d\n\n[user]\nhi");
        assert_eq!(state.scroll, 0);
        assert_eq!(state.content_title, "p");
    }
}
