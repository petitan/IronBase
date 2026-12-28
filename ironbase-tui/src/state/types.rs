//! Common types and enums for TUI state

/// Active pane in the 3-panel layout
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    Collections,
    Documents,
    Detail,
}

impl Pane {
    /// Get next pane (Tab)
    pub fn next(&self) -> Self {
        match self {
            Pane::Collections => Pane::Documents,
            Pane::Documents => Pane::Detail,
            Pane::Detail => Pane::Collections,
        }
    }

    /// Get previous pane (Shift+Tab)
    pub fn prev(&self) -> Self {
        match self {
            Pane::Collections => Pane::Detail,
            Pane::Documents => Pane::Collections,
            Pane::Detail => Pane::Documents,
        }
    }
}

/// Currently active modal (if any)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Search,
    Actions,
    Help,
    Confirm,
    Insert,
    Index,
    Query,
    Export,
    Filter,
    ErrorDetail,
    NewCollection,
    Script,
    ServerInfo,
    Update,
    Database,
    ApiKey,
    Fulltext,
    Fuzzy,
    Acl,
    Listener,
    VectorSearch,
    Rag,
    Connect,
    Schema,
    Distinct,
    Bulk,
    Transaction,
    AdminCollections,
    McpBrowser,
}

/// The open modal and the state it owns: it is created when the modal opens
/// and dropped when it closes, so a modal never shows a previous opening's
/// state. `Plain` is for the modals without state of their own (or whose
/// state is view state kept in `App`); `kind` names the modal either way.
// One value of it lives in `App` (one modal is open at a time), so its size
// is the largest modal state's either way; boxing each variant would add an
// indirection to every access for nothing
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum OpenModal {
    Plain(Modal),
    NewCollection(crate::state::NewCollectionState),
    ServerInfo(crate::modals::server_info::ServerInfoState),
    Update(crate::modals::update::UpdateState),
    Export(crate::state::ExportState),
    Fulltext(crate::state::FulltextState),
    Fuzzy(crate::state::FuzzyState),
    Database(crate::state::DatabaseState),
    Insert(crate::state::InsertState),
    Query(crate::state::QueryState),
    ApiKey(crate::modals::api_key::ApiKeyState),
    Acl(crate::modals::acl::AclState),
    Listener(crate::modals::listener::ListenerState),
    Index(crate::state::index::IndexState),
    Vector(crate::state::vector::VectorSearchState),
    Script(crate::state::script::ScriptState),
    Rag(crate::state::rag::RagState),
    Connect(crate::state::connect::ConnectState),
    Schema(crate::state::schema::SchemaState),
    Distinct(crate::state::distinct::DistinctState),
    Bulk(crate::state::bulk::BulkState),
    Transaction(crate::state::transaction::TransactionState),
    AdminCollections(crate::state::admin::AdminCollectionsState),
    McpBrowser(crate::state::mcp::McpBrowserState),
    /// A confirm dialog; `previous` is the modal it was opened from, given
    /// back as it was when the dialog closes (`None`: back to the panes)
    Confirm {
        state: crate::modals::confirm::ConfirmState,
        previous: Option<Box<OpenModal>>,
    },
}

impl OpenModal {
    /// A modal of `kind` with a fresh, empty state (the `open_*` functions
    /// fill theirs in; this is what a modal starts from without them)
    pub fn new_default(kind: Modal) -> Self {
        match kind {
            Modal::NewCollection => OpenModal::NewCollection(Default::default()),
            Modal::ServerInfo => OpenModal::ServerInfo(Default::default()),
            Modal::Update => OpenModal::Update(Default::default()),
            Modal::Export => OpenModal::Export(Default::default()),
            Modal::Fulltext => OpenModal::Fulltext(Default::default()),
            Modal::Fuzzy => OpenModal::Fuzzy(Default::default()),
            Modal::Database => OpenModal::Database(Default::default()),
            Modal::Insert => OpenModal::Insert(Default::default()),
            Modal::Query => OpenModal::Query(Default::default()),
            Modal::ApiKey => OpenModal::ApiKey(Default::default()),
            Modal::Acl => OpenModal::Acl(Default::default()),
            Modal::Listener => OpenModal::Listener(Default::default()),
            Modal::Index => OpenModal::Index(Default::default()),
            Modal::VectorSearch => OpenModal::Vector(Default::default()),
            Modal::Script => OpenModal::Script(Default::default()),
            Modal::Rag => OpenModal::Rag(Default::default()),
            Modal::Connect => OpenModal::Connect(Default::default()),
            Modal::Schema => OpenModal::Schema(Default::default()),
            Modal::Distinct => OpenModal::Distinct(Default::default()),
            Modal::Bulk => OpenModal::Bulk(Default::default()),
            Modal::Transaction => OpenModal::Transaction(Default::default()),
            Modal::AdminCollections => OpenModal::AdminCollections(Default::default()),
            Modal::McpBrowser => OpenModal::McpBrowser(Default::default()),
            Modal::Confirm => OpenModal::Confirm {
                state: Default::default(),
                previous: None,
            },
            Modal::Search | Modal::Actions | Modal::Help | Modal::Filter | Modal::ErrorDetail => {
                OpenModal::Plain(kind)
            }
        }
    }

    pub fn kind(&self) -> Modal {
        match self {
            OpenModal::Plain(kind) => *kind,
            OpenModal::NewCollection(_) => Modal::NewCollection,
            OpenModal::ServerInfo(_) => Modal::ServerInfo,
            OpenModal::Update(_) => Modal::Update,
            OpenModal::Export(_) => Modal::Export,
            OpenModal::Fulltext(_) => Modal::Fulltext,
            OpenModal::Fuzzy(_) => Modal::Fuzzy,
            OpenModal::Database(_) => Modal::Database,
            OpenModal::Insert(_) => Modal::Insert,
            OpenModal::Query(_) => Modal::Query,
            OpenModal::ApiKey(_) => Modal::ApiKey,
            OpenModal::Acl(_) => Modal::Acl,
            OpenModal::Listener(_) => Modal::Listener,
            OpenModal::Index(_) => Modal::Index,
            OpenModal::Vector(_) => Modal::VectorSearch,
            OpenModal::Script(_) => Modal::Script,
            OpenModal::Rag(_) => Modal::Rag,
            OpenModal::Connect(_) => Modal::Connect,
            OpenModal::Schema(_) => Modal::Schema,
            OpenModal::Distinct(_) => Modal::Distinct,
            OpenModal::Bulk(_) => Modal::Bulk,
            OpenModal::Transaction(_) => Modal::Transaction,
            OpenModal::AdminCollections(_) => Modal::AdminCollections,
            OpenModal::McpBrowser(_) => Modal::McpBrowser,
            OpenModal::Confirm { .. } => Modal::Confirm,
        }
    }
}

/// The open `$variant` modal's state, borrowing only `$app.open_modal` (so
/// `$app.db` and the other fields stay usable next to it); the caller returns
/// when that modal is not open
macro_rules! open_state {
    ($app:expr, $variant:ident) => {
        match &mut $app.open_modal {
            Some($crate::state::OpenModal::$variant(state)) => state,
            _ => return,
        }
    };
}
pub(crate) use open_state;

/// Connection type for permission checks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionType {
    /// Loopback (127.0.0.1, localhost, ::1)
    Localhost,
    /// Private network (10.x, 172.16-31.x, 192.168.x)
    Internal,
    /// Public network
    External,
    /// Unknown (stdio or not determined)
    #[default]
    Unknown,
}

impl ConnectionType {
    /// The connection type of a server URL, by its host: `localhost` or a
    /// loopback address is local, a private address (IPv4 private ranges,
    /// IPv6 unique local) internal, anything else external. Only the host
    /// counts: `localhost` in a domain (`localhost.example.com`), a path or
    /// a query does not make a URL local. A URL that does not parse, or
    /// is not HTTP(S), is external.
    pub fn from_url(url: &str) -> Self {
        let Ok(parsed) = reqwest::Url::parse(url) else {
            return Self::External;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return Self::External;
        }
        let host = parsed
            .host_str()
            .unwrap_or_default()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();
        if host == "localhost" {
            return Self::Localhost;
        }
        match host.parse::<std::net::IpAddr>() {
            Ok(ip) if ip.is_loopback() => Self::Localhost,
            Ok(std::net::IpAddr::V4(ip)) if ip.is_private() => Self::Internal,
            // fc00::/7
            Ok(std::net::IpAddr::V6(ip)) if ip.segments()[0] & 0xfe00 == 0xfc00 => Self::Internal,
            _ => Self::External,
        }
    }

    /// Check if this is a localhost connection
    pub fn is_localhost(&self) -> bool {
        matches!(self, Self::Localhost | Self::Unknown) // Unknown = stdio = localhost
    }
}

/// Search mode - collections or document content
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchMode {
    #[default]
    Collections,
    Document,
}

/// Editor mode - insert or edit
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    Insert,
    Edit,
}

/// Database open/create mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DatabaseMode {
    #[default]
    Open,
    Create,
}

#[cfg(test)]
mod tests {
    use super::ConnectionType;

    /// Only the URL's host decides: a domain, path or query that merely
    /// contains `localhost` or a loopback/private address used to count as
    /// that (and a local connection unlocks the admin key)
    #[test]
    fn test_connection_type_from_url_host() {
        for url in [
            "http://localhost:8080/mcp",
            "https://LOCALHOST/mcp",
            "http://127.0.0.1:8080",
            "http://127.1.2.3",
            "http://[::1]:8080/mcp",
        ] {
            assert_eq!(
                ConnectionType::from_url(url),
                ConnectionType::Localhost,
                "{url}"
            );
        }
        for url in [
            "http://192.168.2.211:8080/mcp",
            "http://10.0.0.5",
            "https://172.16.0.1",
            "http://[fd00::1]/mcp",
        ] {
            assert_eq!(
                ConnectionType::from_url(url),
                ConnectionType::Internal,
                "{url}"
            );
        }
        for url in [
            "http://localhost.example.com/mcp",
            "https://db.example.com/mcp?via=127.0.0.1",
            "https://db.example.com/localhost/mcp",
            "https://api10.example.com",
            "http://172.32.0.1",
            "https://8.8.8.8",
            "not a url",
            "ftp://localhost/mcp",
        ] {
            assert_eq!(
                ConnectionType::from_url(url),
                ConnectionType::External,
                "{url}"
            );
        }
    }
}
