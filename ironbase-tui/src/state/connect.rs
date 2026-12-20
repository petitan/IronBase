//! Connection modal state: the server URL, API key and TLS check of an HTTP
//! connection, changed for this session (the config file is not written)

use crate::widgets::{Input, InputOutcome, TextInput};
use crossterm::event::KeyCode;

/// The focused field of the connection modal
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectField {
    #[default]
    Url,
    ApiKey,
    Insecure,
}

/// Connection modal state
#[derive(Debug, Clone, Default)]
pub struct ConnectState {
    pub url: TextInput,
    /// Shown masked
    pub api_key: TextInput,
    /// Accept an invalid TLS certificate
    pub insecure: bool,
    pub focus: ConnectField,
    pub error: Option<String>,
}

impl ConnectState {
    /// The modal prefilled with the current connection's settings (`error`:
    /// why the modal opened, e.g. a failed connection at startup)
    pub fn new(url: &str, api_key: Option<&str>, insecure: bool, error: Option<String>) -> Self {
        Self {
            url: TextInput::new(url),
            api_key: TextInput::new(api_key.unwrap_or("")),
            insecure,
            focus: ConnectField::Url,
            error,
        }
    }

    pub fn next_field(&mut self) {
        self.focus = match self.focus {
            ConnectField::Url => ConnectField::ApiKey,
            ConnectField::ApiKey => ConnectField::Insecure,
            ConnectField::Insecure => ConnectField::Url,
        };
    }

    pub fn prev_field(&mut self) {
        self.focus = match self.focus {
            ConnectField::Url => ConnectField::Insecure,
            ConnectField::ApiKey => ConnectField::Url,
            ConnectField::Insecure => ConnectField::ApiKey,
        };
    }

    /// The key as given: `None` when empty (no key is sent)
    pub fn api_key_value(&self) -> Option<String> {
        let key = self.api_key.value().trim();
        (!key.is_empty()).then(|| key.to_string())
    }

    /// An editing key (or paste) for the focused field; Space toggles the
    /// TLS check when it has the focus. A change clears the error.
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        let outcome = match self.focus {
            ConnectField::Url => self.url.apply(input),
            ConnectField::ApiKey => self.api_key.apply(input),
            ConnectField::Insecure => match input {
                Input::Key(KeyCode::Char(' '), _) => {
                    self.insecure = !self.insecure;
                    InputOutcome::Changed
                }
                _ => InputOutcome::Ignored,
            },
        };
        if outcome == InputOutcome::Changed {
            self.error = None;
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(c: char) -> Input<'static> {
        Input::Key(KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn test_input_goes_to_the_focused_field() {
        let mut state = ConnectState::new("http://a", None, false, Some("old".into()));
        state.handle_input(key('b'));
        assert_eq!(state.url.value(), "http://ab");
        assert_eq!(state.error, None);

        state.next_field();
        state.handle_input(Input::Paste(" sk-1 "));
        assert_eq!(state.api_key_value().as_deref(), Some("sk-1"));

        state.next_field();
        assert_eq!(state.handle_input(key('x')), InputOutcome::Ignored);
        state.handle_input(key(' '));
        assert!(state.insecure);
        assert_eq!(state.url.value(), "http://ab");

        state.next_field();
        assert_eq!(state.focus, ConnectField::Url);
        state.prev_field();
        assert_eq!(state.focus, ConnectField::Insecure);
    }

    #[test]
    fn test_an_empty_key_is_no_key() {
        let state = ConnectState::new("http://a", Some("  "), false, None);
        assert_eq!(state.api_key_value(), None);
    }
}
