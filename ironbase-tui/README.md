# IronBase TUI

Terminal User Interface for IronBase NoSQL database.

> [Magyar verzió / Hungarian version](docs/README_HU.md)

## Installation

```bash
# Release build
cargo build --release -p tuti-tui

# Binary location:
./target/release/tuti-tui
```

Every release (GitHub Releases) also has prebuilt binaries: `ironbase-tui-linux`, `ironbase-tui-macos`,
`ironbase-tui-windows.exe`.

## Usage

```bash
# Default (http://127.0.0.1:8080)
tuti-tui

# Remote server
tuti-tui --url https://192.168.0.136:8080/mcp

# Accept self-signed certificate
tuti-tui --url https://192.168.0.136:8080/mcp --insecure

# With API key
tuti-tui --url https://192.168.0.136:8080/mcp -k sk-xxx --insecure

# API key from environment variable
IRONBASE_API_KEY=sk-xxx tuti-tui --url https://192.168.0.136:8080/mcp --insecure

# Local database through a server process the TUI starts (stdio)
tuti-tui --server ./mcp-ironbase-server mydata.mlite
```

## CLI Options

```
Usage: tuti-tui [OPTIONS] [DATABASE]

Arguments:
  [DATABASE]  Database file path (.mlite) - required for stdio transport

Options:
      --url <URL>              MCP server URL for HTTP transport (e.g. --url https://localhost:8080/mcp) [alias: --http]
  -k, --api-key <API_KEY>      API key for authentication [env: IRONBASE_API_KEY]
      --insecure[=<INSECURE>]  Accept self-signed/invalid TLS certificates (for HTTPS with self-signed certs); `--insecure=false` turns off the config's setting [env: MCP_INSECURE]
      --server <SERVER>        MCP server executable path for stdio transport
      --log-file <LOG_FILE>    Log file path (default: state/data dir, ironbase-tui/tuti-tui.log)
      --config <CONFIG>        Config file path (default: config dir, ironbase-tui/config.toml)
      --no-save                Do not write the config file on exit (theme, last database)
      --theme <THEME>          Color theme for this run (Claude, Dark, Light, Ocean); not saved
      --lang <LANG>            UI language for this run (hu, en); not saved
  -h, --help                   Print help
  -V, --version                Print version
```

`--insecure` takes an optional value: `--insecure=false` turns off `mcp_insecure` from the config for this
run (env: `MCP_INSECURE`). Precedence: command-line flag > environment variable > config file > default.
Exit status: 0 on a normal exit, 1 on an error, 2 on a usage error or without a terminal.

API key administration (`Shift+K`, `IRONBASE_ADMIN_KEY`) works over a local connection only (`localhost` or a
loopback address, or stdio): the admin key is never sent to another host. A created key is shown once in
the modal (`c` copies it) and is not written to any file.

## Keyboard Shortcuts

The tables below are generated from the key map (`src/keymap.rs`), like the help (`?`), so they list exactly
what the keys do. A key that does not apply in the current state passes to the next row with the same key
(`e`: the error details while there is an error, else edit; `Esc`: stop a running load, else clear the filter).
A capital letter works with Shift or CapsLock.

<!-- BEGIN GENERATED KEYS: UPDATE_README=1 cargo test -p tuti-tui readme -->

### Navigation

| Key | Action |
|-----|--------|
| `Tab` | Next pane |
| `Shift+Tab` | Previous pane |
| `↑` / `k` | Up in the list |
| `↓` / `j` | Down in the list |
| `PgUp` | Previous page |
| `PgDn` | Next page |
| `Home` / `g` | To the start of the list |
| `End` / `Shift+G` | To the end of the list |
| `Esc` | Clear the filter (if any) |

### Functions

| Key | Action |
|-----|--------|
| `Esc` | Stop the running load |
| `Ctrl+C` / `q` | Quit |
| `/` | Search |
| `a` | Actions menu |
| `?` | Help |
| `f` | Visual filter |
| `Shift+F` | Full-text search |
| `Shift+V` | Vector search and indexes |
| `Shift+E` | RAG & embedding |
| `r` | Reload the data |
| `Shift+R` | Refresh the collection list |
| `e` | Error details (if there is an error) |
| `t` | Next theme |
| `Shift+I` | Server info |
| `Shift+U` | Check for updates |
| `Shift+K` | API keys |
| `Shift+A` | ACL rules |
| `Shift+L` | Listeners |

### Collections and documents

| Key | Action |
|-----|--------|
| `i` | Insert a document |
| `e` | Edit the document |
| `d` | Delete the document |
| `y` | Copy the document to the clipboard |
| `n` | Next match (Details) |
| `Shift+N` | Previous match (Details) |
| `Shift+D` | Drop the collection |
| `Shift+P` | Edit the collection's ACL |

### Actions (`a`)

| Key | Action |
|-----|--------|
| `a` then `i` | Insert a document |
| `a` then `e` | Edit the document |
| `a` then `d` | Delete the document |
| `a` then `y` | Copy the document to the clipboard |
| `a` then `c` | Create a collection |
| `a` then `n` | Rename the collection |
| `a` then `m` | Edit the schema (JSON Schema) |
| `a` then `u` | Distinct values of a field |
| `a` then `z` | Fuzzy (similarity) search |
| `a` then `w` | Bulk write (update/delete/insert_many, upsert) |
| `a` then `t` | Transaction (begin, commit, roll back) |
| `a` then `a` | Administer collections (hidden, protected) |
| `a` then `p` | MCP resources and prompts |
| `a` then `Shift+D` | Drop the collection |
| `a` then `x` | Index management |
| `a` then `r` | Query (JSON) |
| `a` then `f` | Visual filter |
| `a` then `o` | Export the collection |
| `a` then `s` | IronRhai scripts |
| `a` then `b` | Open/create a database |
| `a` then `k` | Connection: server URL, API key |

The actions menu (a) and each window show their own keys in their bottom line.

<!-- END GENERATED KEYS -->

### Details pane

`j`/`k`, `↑`/`↓` and `PgUp`/`PgDn` scroll the document and stop at its last row (the bottom border shows the
rows on screen); `g`/`G`, `Home`/`End` go to its top and last page. `/` searches in the document and jumps to
the first match, `n`/`N` go to the next / previous one (the current one is underlined).

### Windows

| Opened with | In the window |
|-------------|---------------|
| `a` then `x` | Index management. The create form (`n`) makes a B+ tree, fulltext or fuzzy index (`Ctrl+T` switches): B+ tree single or compound, unique, sparse; fulltext language, minimum word length, accent folding; fuzzy algorithm and threshold (0–1). `Tab` moves between the fields, `Space` toggles or cycles the focused option |
| `Shift+I` | Server info (with the `ping` round trip; `m` opens the MCP resources and prompts); its Maintenance section shows the storage wastage, `p` runs a checkpoint (`db_checkpoint`), `c` a compaction (`db_compact`, a background job, after a confirm), `r` reloads and asks for the job again (localhost only) |
| `Shift+K` | API Key management |
| `Shift+A` | ACL rules: `Enter` view, `e` edit, `d` delete; `c` removes the rules of collections that no longer exist (`acl_cleanup`, after a confirm; a hidden collection still exists). Local server only for the changes |
| `Shift+V` | Vector search, vector index creation and list (`Tab` switches the tab). The create form: `↑`/`↓` move between its fields (name, dimension, metric, `max_vectors`, HNSW `m`, `ef_construction`, `ef_search`; they start at the server's defaults, `max_vectors` 100000 meaning a ceiling derived from the RAM), `Space` switches the metric |
| `Shift+F` | Fulltext search (`fulltext_search`) on the collection's fulltext-indexed fields: `Tab` field, `Ctrl+F` every field at once, `Ctrl+O` any word (OR, the server's default) / every word (AND), `Ctrl+G` the AND search's scope (within the document / within one chunk), `Ctrl+T` highlighted snippets in place of the preview, `Ctrl+N` the minimum score field; `Ctrl+R` shows how the field's index tokenizes the query (`fulltext_analyze`) |
| `Shift+E` | RAG and embedding (`Tab` on the other tabs switches the tab). Search tab (`search`): `Tab` moves between the query, the limit and the metadata filter (JSON, e.g. `{"year": 2026}`; empty: none), `Ctrl+B` asks for one citation-marked context block in place of the documents, `Ctrl+G` for the diagnostics, `Ctrl+D` loads every chunk of the selected document in order (`rag_chunks_load`; `↑`/`↓`, `PgUp`/`PgDn` scroll, `Esc` goes back to the results). Models tab: `e` opens the auto-embedding form for the selected provider (source and target field, expected dimension — 0: the provider's —, keep existing vectors, chunking mode with chunk size and overlap; it starts from the collection's configuration, `↑`/`↓` move, `Space` switches, `Enter` enables). The model is always the provider's: the server stores its name. The status box shows the stored vectors' model, dimension and chunking, a running re-embed's shadow field and why the configuration needs attention |
| `a` then `z` | Fuzzy (similarity) search (`fuzzy_search`) on the collection's fuzzy-indexed fields: `Tab` field, `Ctrl+G` algorithm (the index's own, `jaro_winkler`, `levenshtein`, `damerau_levenshtein`), `Ctrl+N` the threshold field (empty: the index's own; 0–1), `Ctrl+T` the matched value highlighted |
| `a` then `s` | IronRhai scripts. In the list `s` shows the selected script's run statistics (`script_stats`), `h` its history: digits type a version number and `Enter` opens that version read-only (`script_version_get`, older ones than the history lists too; `Esc` clears the number), `r` rolls back to the selected one. Saving a script whose only change is its tags keeps its version (`script_tags_add` / `script_tags_remove`); a change to its code, description or name saves a new version |
| `a` then `b` | Open / switch database (over HTTP it asks first: the switch applies to every client of the server) |
| `a` then `n` | Rename the selected collection (the server moves its indexes, ACL entries and RAG configuration with it) |
| `a` then `m` | Edit the selected collection's JSON Schema (Ctrl+S saves; an empty text or `null` removes it) |
| `a` then `u` | Distinct values of a field (`distinct`) under the active filter; a dotted name works too |
| `a` then `w` | Bulk write: `update_many`, `delete_many`, `insert_many`, or an upsert (`update_one`); the filter starts as the active filter. `Ctrl+G` operation, `Ctrl+O` field, `Ctrl+U` upsert; `Ctrl+S` counts the documents first and writes only after a confirm (it starts on Cancel) |
| `a` then `t` | Transaction: `b` begin; while it is open, inserting, editing and deleting a document go into it (the header shows `[TX #id: writes]`, the browser shows the old state until the commit). `c` commit, `a` roll back (asked first when there are writes), `r` refresh the server's write lock state. Bulk writes, opening another database and connecting elsewhere are refused until it ends; quitting rolls it back |
| `a` then `a` | Collection administration (`IRONBASE_ADMIN_KEY` set and a local server): every collection, the hidden ones too, with its flags. `n` creates a system collection, `s` / `p` / `h` switch the selected one's system / protected / hidden flag, `D` drops it even if protected (type its name to confirm), `r` reloads. The main collection list follows the changes |
| `a` then `p` | MCP resources and prompts (also `m` in the server info): `Tab` switches the list, `Enter` reads a resource or gets a prompt (asking for its arguments; `*` marks a required one), `j`/`k` scroll the text, `y` copies it, `Esc` goes back |
| `a` then `k` | Connection: server URL, API key, TLS check (HTTP; for this session, the config file is not changed) |

If the HTTP connection fails at startup, the connection screen opens with the error and the current settings
(the key masked): correct the URL or the key and press Enter, or Esc to continue without a connection. A failed
connection attempt keeps the old connection.

## Language

The UI is Hungarian (with accents) or English.

- `language = "hu"` or `"en"` in `config.toml` chooses it (any letter case); `--lang` for one run.
- Unset, it follows the system locale: the first set of `LC_ALL`, `LC_MESSAGES`, `LANG`. A value starting with `hu` gives Hungarian, anything else (including `C` and no locale at all, e.g. a container or a Windows service) English.
- An unknown value counts as unset and is logged; the rest of the config still loads.

Every text is translated: the header, the command bar, the panels, the windows, and the status and error messages. A message that comes from the server is shown as the server sent it.

## Editing Text

Every text field uses the same editing keys.

### Single-line fields

Search, filter, names, paths, the query vector, the API key name, the listener fields, the RAG fields.

| Key | Action |
|-----|--------|
| `←` / `→` | Move the cursor |
| `Home` / `End`, `Ctrl+A` / `Ctrl+E` | Start / end of the field |
| `Backspace` / `Delete` | Delete before / under the cursor |
| `Ctrl+U` / `Ctrl+K` | Delete to the start / to the end |
| `Ctrl+W` | Delete the word before the cursor |

A long value scrolls in its field; the terminal's own cursor shows where you type. Exceptions: in the fulltext and RAG search `Ctrl+J` / `Ctrl+K` move in the results (in RAG only while there are results), in the vector search `j` / `k` and the arrows do.

### Multi-line editors

The document editor (insert / edit), the query editor, the IronRhai script code and the RAG import content. All the keys above work on the current line, plus:

| Key | Action |
|-----|--------|
| `Enter` | New line (query editor with results: apply them as the filter; RAG import: start the import) |
| `Tab` | Two spaces (script editor: next field) |
| `↑` / `↓`, `PgUp` / `PgDn` | Previous / next line, 10 lines |
| `Ctrl+Home` / `Ctrl+End` | Start / end of the text |
| `Ctrl+S` | Save (document), run (query), save and run (script) |

Query editor: `Ctrl+G` switches between a `find` filter and an aggregation pipeline (`aggregate`, its own templates; Enter is a newline there and explain is off), `Ctrl+E` explain, `Ctrl+O` the `find` options (projection, sort, index hint; Tab / Shift+Tab move between them, Enter runs), `Ctrl+T` templates, `Ctrl+J` / `Ctrl+K` move in the results. Backspace at a line start and Delete at a line end join the lines; a long line scrolls sideways.

### Pasting

The terminal's bracketed paste is on: a paste arrives in one piece and goes into the focused field only.

- A multi-line editor keeps its lines.
- A single-line field gets one line: line breaks (`\n`, `\r\n`, `\r`) and tabs become spaces.
- A number field (vector dimension, `max_vectors` and HNSW parameters, fulltext minimum word length, RAG chunk size and overlap) takes the digits.
- The new collection name keeps only the characters a name may have.
- With no text field focused, or no window open, the paste is dropped: pasted characters are never taken as commands.

On Windows the console delivers a paste as key presses, so the rules above do not apply there.

## HTTPS Setup with mkcert

Certificates created with `mkcert` are trusted on the local machine, no `--insecure` flag needed.

### Install mkcert

```bash
# Linux (Debian/Ubuntu)
sudo apt install mkcert

# Linux (Arch)
sudo pacman -S mkcert

# macOS
brew install mkcert

# Windows (Chocolatey)
choco install mkcert

# Windows (Scoop)
scoop install mkcert
```

### Install CA and Generate Certificate

```bash
# Install root CA to system trust store (once)
mkcert -install

# Generate certificate for MCP server
cd /path/to/mcp-server
mkcert -key-file key.pem -cert-file cert.pem localhost 127.0.0.1 ::1 192.168.0.136

# Multiple hostnames/IPs:
mkcert -key-file key.pem -cert-file cert.pem \
    localhost 127.0.0.1 ::1 \
    192.168.0.136 myserver.local
```

### MCP Server config.toml

```toml
[tls]
enabled = true
cert_file = "./cert.pem"
key_file = "./key.pem"
```

### Usage with mkcert Certificate

```bash
# No --insecure needed when CA is trusted
tuti-tui --url https://localhost:8080/mcp

# Remote machine (if CA is installed there too)
tuti-tui --url https://192.168.0.136:8080/mcp
```

### WSL2 / Cross-machine Usage

If the server runs in WSL2 and you connect from Windows:

```bash
# In WSL2, generate cert with Windows IP too
mkcert -key-file key.pem -cert-file cert.pem localhost 127.0.0.1 172.19.152.126

# On Windows, install the mkcert CA
# (copy ~/.local/share/mkcert/rootCA.pem and import it)
```

If you don't want to install the CA, use the `--insecure` flag:

```bash
tuti-tui --url https://192.168.0.136:8080/mcp --insecure
```

## Configuration

Config location: `~/.config/ironbase-tui/config.toml` (Linux/macOS) or `%APPDATA%\ironbase-tui\config.toml` (Windows); `--config` overrides it, and with `--no-save` it is not written on exit.

```toml
# Default MCP server URL
mcp_url = "http://127.0.0.1:8080"

# API key (optional)
mcp_api_key = "sk-your-key"

# Accept self-signed certificates
mcp_insecure = false

# Theme: "Claude", "Dark", "Light", "Ocean"
theme = "Claude"

# UI language: "hu" or "en"; unset: the system's (LANG)
language = "en"
```

All four themes keep every text color at WCAG AA contrast (4.5:1) against their background. With the
`NO_COLOR` environment variable set (to any non-empty value, see https://no-color.org) the TUI draws without
colors; the selected row keeps its `▶` mark and the chosen button or option its `[brackets]`.

## Logging

The TUI logs to a file only (never to the terminal): `~/.local/state/ironbase-tui/tuti-tui.log` (Linux), `~/Library/Application Support/ironbase-tui/tuti-tui.log` (macOS) or `%LOCALAPPDATA%\ironbase-tui\tuti-tui.log` (Windows). `--log-file <path>` overrides the location.

| Setting | Value |
|---------|-------|
| Level | `info` by default; `TUTI_TUI_LOG=debug` (off/error/warn/info/debug/trace) overrides it |
| Content | Startup, connection, every MCP tool call (name, duration, outcome), errors shown in the status bar (errors shown inside a modal window are not logged yet), config load/save, shutdown |
| Secrets | API key, admin key and headers are never logged; tool arguments only at `debug`, with secret fields redacted (name contains `password`, `secret`, `token`, `authorization`, `apikey`, `adminkey`, `credential`, or ends in `key`; case, `_` and `-` ignored) |
| Error text | Sanitised before it is written: the API key, the admin key and a key created in the session are masked wherever they occur (values shorter than 6 characters are not tracked); URLs keep scheme, host and path, the userinfo and the query string are masked; control characters are escaped (`\n`). A secret in a URL path is not recognised |
| Size | Above 5 MB the file is rotated to `tuti-tui.log.1` (one previous generation is kept), at startup and while running. If the rotation fails, logging continues in the current file. Two TUI processes sharing one file are not coordinated: no line is lost from the live file, but the previous generation can be replaced early |
| Permissions | `0600` on Unix, for the previous generation too |

## Architecture

```
ironbase-tui/
├── src/
│   ├── main.rs          # CLI, terminal setup
│   ├── lib.rs           # Library root (everything but the binary)
│   ├── runtime.rs       # Event loop: keys, background requests, ticks
│   ├── app.rs           # App state, MCP calls
│   ├── keymap.rs        # Key map of the main screen and the actions menu
│   ├── export.rs        # Export to JSON / CSV
│   ├── config.rs        # config.toml loading / saving
│   ├── logging.rs       # File logging, secret redaction
│   ├── theme.rs         # Color themes
│   ├── db.rs            # Typed MCP calls (ironbase-mcp-types)
│   ├── i18n/            # Texts: Messages trait, hu.rs, en.rs
│   ├── handlers/        # Key and paste handlers, one per modal
│   ├── state/           # Modal state (filter, query, script, RAG, ...)
│   ├── modals/          # Modal rendering
│   ├── panes/           # Collections, documents, detail panels
│   ├── ui/              # Header, command bar, layout
│   ├── widgets/         # TextInput (one line), TextArea (multi-line)
│   ├── mcp/             # MCP client: JSON-RPC, HTTP / stdio transport
│   ├── readme_keys.rs   # Test: the READMEs' key reference matches the key map
│   └── testing.rs       # Fake MCP server for the tests
└── Cargo.toml
```

## Requirements

- Running MCP server (`mcp-ironbase-server`)
- Terminal with UTF-8 support
- Minimum 80x24 character terminal

## Related Projects

- [ironbase-core](../ironbase-core/) - Rust core library
- [mcp-server](../mcp-server/) - MCP protocol server
- [ironbase-bridge](../ironbase-bridge/) - STDIO-HTTP bridge for Claude Desktop
