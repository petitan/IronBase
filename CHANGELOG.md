# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed — Tuti TUI: the ACL, listener, script and RAG screens follow the server's model (tuti-tui 0.3.541, mcp-server 1.0.722)

- **Script dependencies were deleted on save.** The editor did not load a script's `dependencies` and saved it
  without them, and `script_save` stores a missing list as empty. A script is now loaded with its dependencies,
  they are shown and edited (comma-separated), and saved back.
- **A saved script runs as itself.** The editor always ran its text through `script_exec`, which does not run
  the dependencies. When the editor holds the stored script unchanged (just loaded or just saved), it now runs
  through `script_run`: the dependencies first, the run counted in the script's stats. Changed code, name or
  dependencies run as typed; a changed description or tag does not change what runs.
- **Rollback reloaded the wrong script.** After a rollback the editor loaded the script selected in the browse
  list, which a save moves to the top. It now reloads the rolled-back script by name.
- **TLS listeners could not be created.** The form had no certificate or key field, and the server refuses TLS
  without them. The form now has the certificate, the key (only with TLS on) and the description, and says
  which is missing before the server does. The list shows the selected listener's description, certificate and
  key.
- **Editing a listener:** `Enter` opens the selected listener with every stored field (its id fixed). The
  server stores a replaced listener as enabled, so a disabled one is disabled again after the save.
- **ACL:**
  - the editor offers the `anyone` principal (no value field), which it could not edit before;
  - a rule without permissions is a deny rule (`none`; the first match wins), which the editor refused;
  - the permission boxes follow the server's hierarchy (admin ticks write and read, read off clears the
    others), so the saved rule is the rule shown.
- **Server: `acl_cleanup` deleted prefix wildcards.** It skipped only `*`, so a stored `team.*` rule, which the
  ACL matcher applies to every `team.` collection, counted as an orphan and was deleted. Every pattern with `*`
  is now kept.
- **RAG:**
  - the import names its document (`doc_id`) and chooses what an existing one gets (`if_exists`: replace,
    skip, error, append), so a re-import replaces instead of duplicating; it attaches metadata (a JSON object)
    to every chunk;
  - the collection form sets the extra searched fields (`text_fields`) and the fields put in front of each
    chunk's embedding text (`context_fields`), and offers the server's embedding providers (each once), not a
    fixed pair; an untouched form sends a provider the server offers (its default), not `ollama`.
- Tests:
  - A script's dependencies are loaded, shown and saved; the stored script runs through `script_run`, an
    edited one through `script_exec`; a rollback reloads the rolled-back script.
  - A TLS listener is sent with its certificate, key and description, and refused without a certificate; an
    edited disabled listener keeps every field and stays disabled.
  - The ACL editor saves an `anyone` deny rule and implied permissions; `anyone` rules round-trip exactly.
  - The RAG import sends `doc_id`, `if_exists` and `metadata`; the collection form sends `text_fields`,
    `context_fields` and a provider of the server's.
  - The new texts differ between the languages.
  - Server: `acl_cleanup` keeps a `team.*` rule (the wire golden fails without the fix).
### Changed — `ironbase-bridge` on `rmcp`: MCP server on stdio, MCP client over Streamable HTTP (R4)

- The bridge is an MCP proxy built from the official Rust SDK: towards the local client (Claude
  Desktop, VS Code, …) an MCP server on stdio that negotiates any version from `2024-11-05` to
  `2026-07-28`; towards the IronBase server an MCP client over Streamable HTTP, protocol
  `2026-07-28`. It needs a server of this release.
- The client sees the server's name, version, capabilities and instructions. If the server cannot
  be reached at startup, the bridge still answers `initialize`, and connects at the first request
  (each request gets an error until then). After a transport failure it connects again.
- Kept: `--api-key` (`Authorization: Bearer`), the admin key only in `admin_*` tool calls (an
  explicit `admin_key` argument wins), `--insecure`, `--timeout-secs`, `--health-retries`,
  SIGINT/SIGTERM shutdown (also with a request in flight), no redirects (new: a 3xx is not
  followed). A `notifications/cancelled` from the client cancels the call on the server.
- Removed: the hand-written JSON-RPC forwarding, JSON-RPC batches (not part of MCP since
  2025-06-18) and the 10 MB answer limit of the old forwarding.

### Changed — TUI: MCP client on `rmcp`, protocol 2026-07-28 (R3)

- `tuti-tui` talks to the server through the official Rust SDK's client (`rmcp` 3.17): MCP
  **2026-07-28** without a handshake (`server/discover`, then per-request metadata), over Streamable
  HTTP or the stdio of the server process it starts. It needs a server of this release.
- Kept: the API key in `Authorization: Bearer`; no redirects; loopback servers bypass the proxy;
  `--insecure`; a dropped call sends `notifications/cancelled`; a stdio server gets 60 s to exit
  after its stdin closes before it is killed (rmcp's own child-process handling would signal it
  after 3 s).
- The server-info ping is the round trip of a `server/discover` (2026-07-28 has no `ping`).
- Removed: the hand-written JSON-RPC client (`mcp/transport.rs`, `mcp/protocol.rs`) and the
  re-initialization after `-32002` (requests are stateless). The test server (`testing::FakeServer`)
  is an rmcp server, in memory or over Streamable HTTP.
- TLS of the HTTP client: reqwest 0.13 with rustls on **aws-lc-rs** (post-quantum key exchange) and
  the operating system's certificate store (before: reqwest 0.12, `ring`, bundled Mozilla roots).
  The release build of the TUI and the bridge now compiles aws-lc (cmake; NASM on Windows). The
  server's TLS (#303) is unchanged.

### Changed — MCP server: HTTP on `rmcp` Streamable HTTP; clients must send the Streamable HTTP headers (R2; ironbase-core 0.3.540, mcp-server 1.0.721)

- **Breaking for HTTP clients:** `/mcp` is the MCP Streamable HTTP transport of `rmcp`. A POST must
  send `Accept: application/json, text/event-stream` (else 406) and, after the handshake, the
  `MCP-Protocol-Version` header; 2026-07-28 requests also send `Mcp-Method` (and `Mcp-Name` for
  tool calls). The TUI and `ironbase-bridge` are updated in the next steps (R3, R4) and released
  together with the server.
- Same handler as stdio (`mcp_server::IronBaseMcp`), with the service backend: the API key
  (`Authorization: Bearer`, else the tool's `api_key` argument), the localhost-only tools, the ACL,
  the resource authorization (-32001) and the tool time limit (-32008) work as before; the
  `admin_*` tools are listed only for localhost callers.
- Every request is stateless (no `Mcp-Session-Id`): one JSON answer per POST. Protocols
  `2024-11-05` to `2026-07-28`. A client that goes away cancels its running tool.
- The `Host` header is not validated, as before (rmcp's DNS-rebinding check is off); the listeners
  and the ACL decide who may connect.
- Removed: the hand-written HTTP JSON-RPC dispatch (`http_server/handler.rs`, `client.rs`,
  `response.rs`, `state.rs`), the per-client `initialize` tracking, the request tracker
  (`cancellation.rs`), the JSON-RPC types (`transport/`) and the unused `tower 0.4` and
  `tower-http` dependencies. `tests/e2e_smoke.sh` sends the new headers.

### Changed — MCP server: stdio on the official Rust SDK (`rmcp` 3.17), protocol 2026-07-28 (R1; ironbase-core 0.3.539, mcp-server 1.0.720)

- The stdio transport runs on `rmcp`, which owns the protocol: JSON-RPC framing, the lifecycle,
  version negotiation and cancellation. The server speaks the newest revision, **2026-07-28**:
  - no `initialize` handshake; `server/discover`; per-request `_meta`;
  - `resultType` on every result.
- Older clients keep working: `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05` are
  negotiated through `initialize`. Before, only `2025-06-18` was answered, whatever the client asked.
- Tool names, arguments and result texts are unchanged:
  - a tool result is the pretty-printed JSON;
  - a tool error is a result with `isError` and the `[Error <code>] …` text.
- New in stdio:
  - a `notifications/cancelled` stops a running tool (the cooperative cancel flag);
  - requests run concurrently, and answers are matched by id (JSON-RPC);
  - the `initialize` answer carries the server instructions, as in HTTP mode.
- A message that is not a typed MCP request (for example, `params` that is not an object) gets an
  id-less `Invalid request` (-32600). The session continues.
- Removed: the hand-written stdio JSON-RPC loop (`main.rs`) and its duplicate `HandlerContext`
  (`transport/handler.rs`), replaced by one handler, `mcp_server::IronBaseMcp`.

### Fixed — `find_with_hint` answers when the filter cannot use the hinted index (#325; ironbase-core 0.3.538, mcp-server 1.0.719)

- A hint the filter cannot use (an empty filter, a filter on another field, `$ne`) failed with
  `Cannot use index '…' for this query`. As in MongoDB, the query now returns its documents: it runs
  unhinted, with sort, skip, limit and projection. A full scan of the hinted index would drop the
  documents the index has no key for (missing or null field), so the unhinted plan is used.
- The `_id` index can be hinted (it is not among the planner's indexes, so it planned nothing).
- An index that does not exist is still an error, also for an empty collection
  (`Index '…' not found (hint)`).
- MCP `find_with_hint` accepts `filter` as an alias of `query`, as `find` does.
- Python, C#, MCP and Rhai share the core path.

### Fixed — `distinct` takes the elements of an array (#322; ironbase-core 0.3.537, mcp-server 1.0.718)

- As in MongoDB, `distinct` on a field holding an array returns the array's elements, one level deep (a nested
  array is one value; an empty array gives no value), on a top-level and a dotted path alike. It returned
  the whole arrays: `{"tags": ["rust","db"]}` gave `["rust","db"]` as one value.
- The `_id` query path goes through the same collection, so it also drops duplicate values now.
- Every entry point (Rust, Python, C#, MCP `distinct`, Rhai) shares the one core path. The wire-format
  golden case `distinct / array elements` now records `["rust","db","go"]`.
- The indexed path is unchanged: it still runs only when the index holds every document once under a
  scalar key, so an array field is scanned (an indexed array `distinct` is a possible later optimization).

### Changed — Tuti TUI: documentation (phase 8)

- The READMEs' key reference (`ironbase-tui/README.md`, `ironbase-tui/docs/README_HU.md`) is generated from the
  key map and the language layer, like the in-app help; a test fails when it drifts
  (`UPDATE_README=1 cargo test -p tuti-tui readme` rewrites it). Below it, each window's own keys.
- The Hungarian README follows the English one again (it missed the windows, the CLI options, the
  configuration and the logging details); the CLI block is the program's `--help` output; both say that
  every text is translated (the old note said the windows were not yet).
- `ironbase-tui/PLAN_ACL_UPDATE.md` removed: every item of it is implemented (ACL and listener windows,
  connection type in the header, API keys over a local connection only).
- Release notes (`release.yml`): the TUI usage no longer shows the nonexistent `--db` option (the database is
  the positional argument) and uses `--url`; the build comment no longer says the TUI has its own version
  (it takes the workspace's).
- `CLAUDE.md`: TUI section (build, tests, the rules of the typed calls, texts, key map, windows, tests).

### Added — Tuti TUI: MCP resources, prompts and ping (tuti-tui 0.3.536)

- `a` then `p` (or `m` in the server info) opens the MCP browser: the server's resources and prompts in two tabs
  (`Tab`). `Enter` reads a resource (`resources/read`) or gets a prompt (`prompts/get`); a prompt that takes
  arguments asks for them first, one input each, and refuses to send while a required one is empty (an empty
  optional one is left out). The text scrolls (`j`/`k`, PgUp/PgDn, `g`/`G`) and `y` copies it.
- The server info shows the `ping` round trip and the prompts as typed results.
- The client sends these methods through one typed path: the result is parsed strictly (a wrong shape is an
  error naming the method, not an empty list), and a server that restarted is initialized again once, as for a
  tool call (not for `ping`, which needs no handshake).

### Changed — MCP server: resources and prompts listed again (mcp-server 1.0.717)

- `resources/list` and `prompts/list` answered with empty lists since January 2026 ("temporarily disabled", with
  no reason recorded), while `resources/read` and `prompts/get` worked. Both list again: the 18 prompts, and the
  database statistics plus, for each visible, non-system collection (sorted by name), its overview, schema and
  indexes. Over HTTP, `resources/list` needs the same rights as `collection_list` (API key, ACL), since it names
  the collections. The results have shared types (`ironbase_mcp_types::protocol`), pinned by the wire-format
  golden test.

### Fixed — MCP server: `discover-schema` prompt's `sample_size` (mcp-server 1.0.717)

- MCP sends prompt arguments as strings, but `sample_size` was read only as a number, so `"5"` fell back to 10. A
  numeric string is accepted now; a number still is.

### Added — Tuti TUI: collection administration and ACL cleanup (tuti-tui 0.3.535)

- `a` then `a` opens the collection administration modal (`admin_collection_*`): every collection, the hidden ones
  too, with its flags as words. `n` creates a system collection, `s` / `p` / `h` switch the selected collection's
  system / protected / hidden flag (only that flag is sent), `D` drops it even if protected, after its name is
  typed. Each change reloads the list and the main collection list. The admin key goes only to a local server; the
  modal says what is missing otherwise.
- `c` in the ACL modal removes the rules of collections that no longer exist (`acl_cleanup`), after a confirm
  that starts on Cancel, and lists the collections whose rules it removed.
- The admin key is read from the environment in one place (`state::admin::admin_key_from_env`), also for the API
  key modal.

### Added — MCP server: collection flags (mcp-server 1.0.716)

- `admin_collection_list` also returns each collection's flags (`flags`: name → `is_system`, `protected`,
  `hidden`); the other fields are unchanged. The four `admin_collection_*` responses have shared types
  (`ironbase_mcp_types`), with a wire-format golden test written before the change.

### Fixed — MCP server: `acl_cleanup` and hidden collections (mcp-server 1.0.716)

- `acl_cleanup` took a hidden collection for a dropped one and deleted its ACL rules, so the default rules applied
  to it from then on. It now checks every collection, the hidden ones too.

### Added — Tuti TUI: script tags, statistics and any version (tuti-tui 0.3.534)

- Saving a script whose only change is its tags sends `script_tags_remove` / `script_tags_add` instead of
  `script_save`: the version stays (the server's tag tools do not archive one). A save with nothing changed sends
  nothing; a change to the code, description or name saves a new version as before. A failed tag save keeps the
  change unsaved, so the next save sends it again, and reloads the list with the server's tags.
- `s` in the script list loads the selected script's run statistics (`script_stats`: runs, the last run's outcome,
  average and total time), shown while that script is selected.
- The history takes a typed version number and opens that version read-only with `Enter` (`script_version_get`),
  also one older than the 20 the history lists. The history shows the current version above the list.

### Fixed — Tuti TUI: script history

- The history marked its newest entry as the current version, but `script_history` lists only the archived ones
  (the current version is never among them).

### Added — Tuti TUI: auto-embedding options and status (tuti-tui 0.3.533)

- The RAG modal's Models tab opens an auto-embedding form on `e` instead of enabling at once with fixed
  `content` → `embedding` fields. The form sets the source and target field, the expected dimension (0: the
  provider's), keeping existing vectors (`skip_if_exists`) and chunking (`auto` / `markdown` / `text`, chunk size,
  overlap). It starts from the collection's configuration, otherwise from the server's defaults. The selected
  provider embeds, and its model is shown but never sent: the server's `model` parameter only labels the
  vectors (#334). A refused enable keeps the form with the server's reason.
- The auto-embedding status shows the stored vectors' model, dimension, chunking and skip flag, the shadow field
  of a running re-embed (`reembed_field`) and the server's `reconfiguration_reason`.
- The RAG import's chunking modes and the form share one list (`CHUNK_MODES`).

### Added — Tuti TUI: search filter, context block, diagnostics, whole document (tuti-tui 0.3.532)

- The RAG search tab (`Shift+E`) sends a metadata filter (`filter`, JSON; `Tab` reaches it after the limit), asks
  for the citation-marked context block (`Ctrl+B`, `format: context_block`) and for the diagnostics (`Ctrl+G`,
  `debug: true`). It shows the context block, the diagnostics and the server's degraded-search notice; a body of
  the other format is an error, as before.
- `Ctrl+D` loads every chunk of the selected document in document order (`rag_chunks_load`, adjacent chunks
  merged) with the collection's text field from its RAG configuration (`content` without one), shown in place
  of the results until `Esc`.
- The search tab's help names `Tab` as moving between the fields (it never switched the tab there).

### Added — Tuti TUI: fuzzy search window (tuti-tui 0.3.531)

- Fuzzy (similarity) search from the actions menu (`a` then `z`) on the collection's fuzzy indexes
  (`fuzzy_search`): `Tab` switches the field, `Ctrl+G` the algorithm, `Ctrl+N` focuses the threshold, `Ctrl+T`
  asks for the matched value highlighted. Unset algorithm and threshold are left out of the call, so the
  index's own apply (shown as the placeholder); a threshold outside 0–1 is refused before the call. A hit
  shows its score, the matched value and a preview of the document.

### Added — Tuti TUI: fulltext and fuzzy index creation, HNSW parameters (tuti-tui 0.3.530)

- The index management create form (`a` then `x`, `n`) makes fulltext and fuzzy indexes too, not only B+ tree
  ones: `Ctrl+T` switches the kind. Fulltext: language (`none`, the server's default, `hungarian`, `english`,
  `german`), minimum word length, accent folding. Fuzzy: algorithm (`jaro_winkler`, `levenshtein`,
  `damerau_levenshtein`) and threshold; a threshold outside 0–1 is refused before the call. The form starts from
  the server's defaults.
- The vector index create form (`Shift+V`, create tab) sends `max_vectors` and the HNSW parameters (`m`,
  `ef_construction`, `ef_search`), starting at the server's defaults; `ironbase-mcp-types` names these defaults
  (`DEFAULT_HNSW_M`, `DEFAULT_HNSW_EF_CONSTRUCTION`, `DEFAULT_HNSW_EF_SEARCH`; the wire format is unchanged).

### Fixed — Tuti TUI: the vector index form's fields were unreachable (tuti-tui 0.3.530)

- In the vector modal's create tab only the field name could be edited: `Tab`, the key the help named for the next
  field, was taken by the modal's tab switch before the form saw it, so the dimension (0, which the form refuses)
  and the metric could not be reached and no vector index could be created from the keyboard. The form's fields
  are now reached with `↑`/`↓` (`Tab` keeps switching the tab, as on the other two tabs), and the help says so.
- The dimension's label said "0 = auto", but the server requires a dimension and the form refused 0; the label no
  longer says it.

### Added — Tuti TUI: fulltext search options and query analysis (tuti-tui 0.3.529)

- The fulltext search window (`Shift+F`) sends the server's search options: `Ctrl+F` searches every indexed field
  of the collection at once (`fields`), `Ctrl+O` switches between any word (OR, the server's default) and every word
  (`mode: and`), `Ctrl+G` sets the AND search's scope (within the document, the default, or within one chunk:
  `match_scope: chunk`; it has no effect in OR mode and is not sent with it), `Ctrl+T` asks for highlighted snippets
  (`highlight`) and shows the first one, its matched terms marked, in place of the document preview, and `Ctrl+N`
  moves to a minimum score field (`min_score`; a value that is not a finite number is refused before the search).
  The status line shows the scope the search ran with and, for a document-scope AND, how many documents qualified.
- `Ctrl+R` shows how the selected field's index tokenizes the query (`fulltext_analyze` with the collection and
  field, so the index's language, accent folding and minimum word length apply): the final tokens, each word with
  its stem and why it was dropped, and the stop words removed. The next search shows hits again.

### Fixed — transactions: an ended transaction id no longer holds the write lock; counts change at the commit (ironbase-core 0.3.528, mcp-server 1.0.715)

- A transactional write (`insert_one_tx`, `update_one_tx`, `delete_one_tx`; MCP `transaction_insert_one`,
  `transaction_update_one`, `transaction_delete_one`) with the id of an ended (committed, rolled back) or never
  begun transaction took the database's single write lock before it found that the transaction does not exist, and
  kept it: no commit or rollback ever came for that id, so every later write — transactions and auto-commits, of
  every client — timed out after 5 s, until a rollback named the dead id. Root cause: `acquire_write_lock_with_timeout`
  granted the lock to any id (marking the transaction was skipped when it was missing). Now only an active
  transaction takes the lock: an unknown id fails at once ("Transaction N not found"), and a transaction that ends
  while its write waits for the lock releases it.
- The MCP server's in-memory document counts (`db_stats`, `collection_list`) changed at each transactional insert
  and delete, before the commit, and a rollback did not undo them (the count stayed wrong until a restart). The
  changes are now kept per transaction and applied at a successful commit; a rollback or a failed commit drops them.
- Every MCP tool now has a `Tool` marker with a typed response: `transaction_begin` and `transaction_status` (with
  `NoParams`), and the responses of the seven `transaction_*` tools (`TransactionBeginResponse`,
  `TransactionEndResponse`, `TransactionInsertOneResponse`, `TransactionUpdateOneResponse`, `DeleteResponse`,
  `TransactionStatusResponse`); the server builds its answers from them, the wire format is unchanged (new golden
  cases recorded before the change).

### Added — Tuti TUI: transactions (tuti-tui 0.3.528)

- Actions menu `a`, then `t`: the transaction modal. `b` begins a transaction (`transaction_begin`); while it is
  open, inserting, editing and deleting a document in the browser go into it (`transaction_insert_one`,
  `transaction_update_one`, `transaction_delete_one`), and the header shows `[TX #id: writes]`. The modal lists the
  writes (latest first) and the server's write lock (`transaction_status`: free, held by this transaction, or by
  another client's, whose writes then wait). `c` commits (the browser then reloads), `a` rolls back — asked first
  when there are writes to lose (Cancel by default); `r` refreshes. A failed commit or rollback still ends the
  transaction (the server drops it either way).
- While a transaction is open, a bulk write (no transactional variant: it would wait for the transaction's own
  write lock), opening another database and connecting elsewhere are refused with a message. Quitting with
  uncommitted writes asks first; the exit rolls an open transaction back, so its write lock does not outlive the
  session.
- The actions menu is as tall as its entries (it had 55% of the screen and cut the last entries on a 24-row
  terminal).

### Added — Tuti TUI: maintenance in the server info (tuti-tui 0.3.527, mcp-server 1.0.714)

- The server info modal (`Shift+I`) has a Maintenance section: the storage wastage of `db_stats` (file size,
  estimated live data, bloat ratio, dead writes) and three keys. `p` runs `db_checkpoint` and shows what it flushed
  (indexes, WAL size, operations, time). `c` asks first (Cancel by default; the dialog says that the compaction
  rewrites the file and rebuilds every vector index, which can take long) and then starts `db_compact`; the job's
  state (`embed_job_status`) is shown under the keys. `r` reloads the modal and asks for the job again; a job the
  server no longer lists is reported as finished. Both tools are loopback-only on the server, so over a remote
  connection the TUI says so without a call. Outcomes and errors stay in the modal.
- `db_checkpoint` and `db_compact` have typed responses (`DbCheckpointResponse`, `DbCompactResponse`) and `Tool`
  markers in `ironbase-mcp-types`; the server builds its answers from them, the wire format is unchanged. New golden
  cases: a checkpoint after writes and with nothing pending, a compaction without a job manager and one started as
  a job.

### Added — Tuti TUI: bulk write with preview (tuti-tui 0.3.526)

- Actions menu `a`, then `w`: bulk write on the selected collection — `update_many`, `delete_many`, `insert_many`,
  or an upsert (`update_one` with `upsert`, since `update_many` has none). `Ctrl+G` switches the operation (each
  keeps its own text), `Ctrl+O` the field, `Ctrl+U` the upsert. The filter starts as the browser's active filter;
  an empty filter is every document.
- `Ctrl+S` (or Enter in the filter) first checks the fields (filter and update: JSON objects; insert: a non-empty
  array of objects) and counts the documents the write changes (`count`; insert: the documents given). Nothing to
  update or delete is said in the modal without a dialog. Otherwise a confirm dialog names the collection, the
  number and the operation (an upsert with no match says a document will be inserted; a delete says it cannot be
  undone); it starts on Cancel. The outcome (matched/modified, deleted, inserted, the upserted `_id`, a stale
  vector after a failed re-embed) is shown in the modal and the status bar, and the browser reloads. A successful
  insert empties the editor, so a second `Ctrl+S` does not insert the same documents again.

### Added — Tuti TUI: projection, sort, index hint and total in the query builder (tuti-tui 0.3.525, mcp-server 1.0.713)

- The query builder's `find` mode has three option fields under the editor: projection and sort (JSON objects) and
  an index hint (an index name, as the index list shows it). `Ctrl+O` walks query → projection → sort → hint; in
  the option fields Tab / Shift+Tab move and Enter runs the query (in the editor Tab still indents). An empty field
  is not sent; a field that is not a JSON object is an error in the modal and nothing is sent. The aggregate mode
  has no options.
- Without a hint the query runs with `find` and `include_total`, so the results header shows every match
  (`1000/5432`) — before, it showed the page size as the total. With a hint it runs with `find_with_hint`, which
  has no total (the page limit is shown when it is reached).
- `find_with_hint` has a typed response (`FindResponse`, the same as `find`, never with `total`); the server
  builds its answer from it, the wire format is unchanged. New golden cases: a single and a compound index hint,
  sort/skip/limit, projection, no match, an unknown index, an empty and a missing collection, the missing `hint`
  parameter. A hint whose field the filter does not use is an error (MongoDB scans the whole index), and `filter`
  is not an alias of `query` there: unchanged, see petitan/IronBase#325.

### Added — Tuti TUI: distinct values of a field (tuti-tui 0.3.524, mcp-server 1.0.712)

- Actions menu `a`, then `u`: the distinct values of a field (`distinct`) in the selected collection, under the
  browser's active filter (shown in the modal). Enter runs it; a dotted field name works too. Up to 1000 values are
  shown, and `+` marks a field that has more (one more value is asked for). Editing the field drops the previous
  values; an empty field is not sent; a server error replaces the previous values.
- `distinct` has a typed response (`DistinctResponse` in `ironbase-mcp-types`); the server builds its answer from
  it, the wire format is unchanged. New golden cases pin its values for an indexed field, a nested field, mixed
  numbers, `null` (a missing field gives no value), the `query` filter and its `filter` alias, `limit` (and `0`),
  an unknown field, an empty and a missing collection, and the missing `field` parameter. On an array field it
  returns the whole arrays, where MongoDB returns their elements: unchanged here, see petitan/IronBase#322.
- Fixed (engine): `count_documents` counted documents that `find` did not match when one field had bounds of
  different types, e.g. `{"f": {"$gt": "", "$gte": 0}}` (no value is both a string and a number, so nothing
  matches). The planner kept only the tighter of `$gt`/`$gte` (or `$lt`/`$lte`) and dropped the other bound's type,
  and the count fast path does not post-filter. Such a field now takes the scan path. Found by
  `pbt_query_differential` on CI.
- Fixed: the `distinct` tool schema (`tools/list`) now declares `limit`, which the server already accepted. The TUI
  sends a field name as typed (spaces around it are part of the name); only an all-space name is refused.

### Added — Tuti TUI: aggregation pipelines in the query builder (tuti-tui 0.3.523, mcp-server 1.0.711)

- In the query builder (actions menu `a`, then `r`), Ctrl+G switches between a `find` filter and an aggregation
  pipeline. Ctrl+S runs the pipeline with `aggregate` and lists its results; Ctrl+T offers pipeline templates
  (`$match` + `$group`, group and count, `$sort` + `$limit`, `$project`). Each mode keeps its own text. In pipeline
  mode Enter is a newline (a pipeline is not a filter) and explain is off. A text that is not JSON or not an array is
  not sent; a server refusal (an unknown stage) stays in the modal.
- Fixed: a failed rerun (find or pipeline) and an applied template no longer leave the previous run's results
  under the new text.
- `aggregate` has a typed response (`AggregateResponse` in `ironbase-mcp-types`); the server builds its answer from
  it, the wire format is unchanged. New golden cases pin `$match`/`$project`/`$sort`, `$group` with a missing field
  (`_id: null`), `$sort` + `$limit`, an empty collection, and the errors: an unknown stage, a pipeline that is not an
  array, a missing collection, and an empty pipeline (an `AggregationError`, where MongoDB returns every document;
  unchanged here).

### Fixed — `mcp-server/config.example.toml` described an old server (documentation and test only)

The example config was left over from the old "MCP DOCJL" server. The current server ignores all of these keys:
- `require_auth` under `[database]`
- `[[api_keys]]`, with `mcp_docjl_*` commands
- `[api_keys.rate_limit]`

A copy of the example therefore ran without authentication, while appearing to require it.

- The example now follows `TomlConfig` (`src/http_server/config.rs`), with comments: `[server]`, `[database]`, `[security]`, `[tls]`, `[logging]`, `[compaction]`, `[embedding]`.
  - Optional settings are shown commented out, with their defaults.
  - API keys are created with the `admin_apikey_create` tool (`docs/ACL.md`), not in the config.
- The Windows installer's default config (`wix/config.default.toml`) had the same problem: `require_auth` and `[logging] level`. It now uses `[security] require_api_key` and a commented-out `[logging] core_level`. Its behavior is unchanged.
- New test `config_example_matches_schema` (and the same check for the Windows default): parses the file into `TomlConfig` and fails on any key the server would ignore, using the `serde_ignored` dev-dependency. It checks the commented-out settings too, by uncommenting them first.
- The server itself still accepts unknown keys. Rejecting them (`deny_unknown_fields`) would stop existing configs from loading: those copied from the old example, and installed Windows defaults.

### Added — Tuti TUI: schema editor (tuti-tui 0.3.522, mcp-server 1.0.710)

- Actions menu `a`, then `m`: the selected collection's JSON Schema in a multi-line editor (`schema_get`), saved
  with Ctrl+S (`schema_set`). An empty text or `null` removes the schema. Invalid JSON is not sent; a server
  refusal (a schema that is not an object, an unknown type) stays in the editor; unsaved changes need a second Esc.
- A save first reads the schema again: when another client changed it since it was loaded, the first Ctrl+S warns and
  the second overwrites (as in the document editor). A collection dropped meanwhile fails there, so the save does not
  re-create it (`schema_set` itself still creates a missing collection, see petitan/IronBase#320).
- `schema_set` has a typed response (`SchemaSetResponse` in `ironbase-mcp-types`); the server builds its answer
  from it, the wire format is unchanged. New golden cases pin its errors, the omitted `schema` (removes it), and
  that a `schema_set` on a collection that does not exist creates it (unchanged behaviour).

### Added — Tuti TUI: rename a collection (tuti-tui 0.3.521, mcp-server 1.0.709)

- Actions menu `a`, then `n`: renames the selected collection with `collection_rename` (the dialog starts with the
  current name). The renamed collection stays selected with its filter and sort, even when it moves in the sorted
  list. The same name, an existing name, or a server refusal (e.g. a protected collection) is shown in the dialog
  and changes nothing.
- `collection_rename` has a typed response (`CollectionRenameResponse` in `ironbase-mcp-types`); the server builds
  its answer from it, the wire format is unchanged (new golden cases, including the existing-target error).
- **Bug (MCP server, access control):** `collection_rename` moves the collection's `_system.acl` entry and
  `collection_drop` deletes it, but neither reloaded the live ACL rules: until a restart the renamed collection fell
  back to the default rules (callers its own rules excluded could read it), and a re-created collection with the
  dropped one's name kept the old rules. Both now reload the rules after a successful call, like `acl_set`.
- **Bug (MCP server):** when moving the ACL entries or the RAG configuration to the new name failed after the
  rename, `collection_rename` still answered with a clean success (`0` migrated). Now it answers with an error that
  says the rename itself is done and which move failed; a system collection that does not exist yet still counts as
  nothing to move.
- An error answer to the rename is checked against the collection list: when the server did rename (a lost answer,
  or a failed ACL/RAG move), the dialog closes on the renamed collection and the error is shown, instead of leaving
  the old name, which a retry could no longer rename.

### Added — Tuti TUI: connection screen; URL, API key and TLS check changeable in the app (tuti-tui 0.3.520, mcp-server 1.0.708 — version only, for the release tag)

- A failed HTTP connection at startup left an empty screen with an unaccented one-line error in the status bar;
  the URL or the key could only be corrected by quitting and restarting. Now the connection screen opens with the
  error and the current settings (the API key masked); Enter connects with the corrected values, Esc continues
  without a connection.
- The same screen opens from the actions menu (`a`, then `k`): server URL, API key, TLS certificate check. A failed
  attempt keeps the old connection; a successful one closes the old one cleanly (a stdio server is stopped, not
  killed), reloads the collections, and the permission checks follow the new host (local / internal / external).
- The settings apply to this session only: the config file is not written with them (the key never reaches it).
  A key typed there is masked in the log from the first request.
- A new server is accepted only once a tool call (the collection list) works: the server checks the API key per
  tool call, not at `initialize`, so a wrong key used to look like a successful connection. The old connection is
  closed in the background (a slow stdio server does not freeze the screen).
- The connection screen shows the session's key, without falling back to `IRONBASE_API_KEY` (the command line
  already reads it): a key cleared there no longer comes back on the next opening.
- **Bug:** over HTTP, the database path the server reported was saved on exit as `last_db_path`, and a later stdio
  start opened it as a local file. Now only a local (stdio) database path is remembered.
- The startup and stdio messages ("Nem sikerult betolteni", "MCP szerver inditasi hiba", the stdio path hint)
  now come from the language layer, with accents, in both languages.

### Fixed — Tuti TUI: a database switch over HTTP asks first; `--server` is honored in the switch (tuti-tui 0.3.519, mcp-server 1.0.707 — version only, for the release tag)

- **Bug:** over HTTP, Enter in the database modal called `db_open` at once, which switches the database the
  server serves to every connected client, not only to this TUI. Now a confirm dialog names the server host and
  the path and says the switch applies to every client; it defaults to Cancel, and Cancel returns to the
  database modal with the path kept. A failed `db_open` shows its error in the database modal again.
- **Bug:** after a database switch (HTTP or stdio) whose collection list failed to load, the previous
  database's collections and index names stayed on screen as the new database's. Now the switch clears them
  first; a failed load leaves the list empty, with the error in the status bar.
- **Bug:** in stdio mode the database switch restarted the server from the config's `mcp_server_path`, ignoring
  `--server` (the first start used it). Now `--server` is applied to the effective config (not saved), so every
  start of the session uses the same server binary.

### Fixed — Tuti TUI: the admin key goes to local servers only; CLI conventions (tuti-tui 0.3.518, mcp-server 1.0.706 — version only, for the release tag)

- **Bug (security):** whether a connection was local was decided by substrings of the whole URL, so
  `http://localhost.example.com`, a URL with `127.0.0.1` in its query or path, or any host containing `10.`
  counted as local (or internal). Now only the URL's host decides: `localhost` or a loopback address is local,
  a private address (IPv4 private ranges, IPv6 unique local) internal, anything else (and an unparsable or
  non-HTTP URL) external.
- **Bug (security):** the API key modal's `n`/`r`/`d` checked only that `IRONBASE_ADMIN_KEY` was set, not
  that the connection was local, so a create, revoke or delete sent the admin key to a remote server (the
  list was already local-only). Now the admin key is sent only over a local connection.
- **Bug (security):** the HTTP transport followed redirects, and a 307/308 resends the request body (which can
  carry the admin key) to wherever it points; and a request to a local server went through the system proxy
  (`HTTP_PROXY` and friends), off the machine. Now a 3xx answer is an error, and a loopback server is reached
  without a proxy (remote servers still use it).
- **Bug:** the config was saved by truncating the file and writing it in place (a failed write, such as a full
  disk, left it empty or partial), and from the snapshot loaded at start (a value another session or the user
  wrote meanwhile was overwritten). Now the content goes to a temp file renamed over the target, and the exit
  save reads the file again and applies only what this session changed in the TUI; a file that no longer
  parses is not overwritten. The owner-only mode (0600) applies on Unix.
- **Bug (security):** a created API key was also written to `new_key.txt` in the config directory, where it
  outlived the session. Now it is only shown once in the modal (`c` copies it). A `new_key.txt` left by an
  earlier version is not touched; delete it by hand.
- **CLI:** `--config <PATH>` (config file to read and write), `--no-save` (write nothing on exit),
  `--theme <NAME>` and `--lang <hu|en>` (this run only: the file keeps its own value; a theme switched in
  the TUI is still saved), `--insecure=false` (turns off the config's `mcp_insecure` for this run; a bare
  `--insecure` is on as before). Precedence everywhere: flag > environment variable > config file > default
  (`MCP_INSECURE=0` used to lose to `mcp_insecure = true` in the file). The help names the binary `tuti-tui`
  (it said `ironbase-tui`) and lists the exit status: 0 normal exit, 1 error, 2 usage error or no terminal.

### Fixed — Tuti TUI: a sorted export reads the order from keys, so deep pages stay under the server's limit (tuti-tui 0.3.517, mcp-server 1.0.705 — version only, for the release tag)

- **Bug:** a sorted export paged whole documents by `skip`. The server's sort keeps skip + limit documents in
  a top-k heap and fails once that heap passes its byte limit (`Response size limit exceeded: the sort holds
  skip + limit documents`), so the export of a large sorted collection stopped partway; every page also read
  the whole result again.
- **Fix:** the order comes from pages of keys only: the same `find` with the sort (and `_id` breaking ties),
  projected to `_id` and the sort fields. The server applies the projection before its heap, so the heap holds
  keys, not documents (for large documents, such as RAG chunks with vectors, a fraction of the size). Each key
  page's documents come by `_id` (`$in`, with the view's filter applied again), written in the key order; a
  document deleted or changed out of the view between the two is left out. The export without a sort still
  reads `_id` ranges.
- **Fix:** a page over the server's response byte limit (`Response size limit exceeded`, e.g. 1000 documents
  with large vectors) stopped every export, sorted or not. Now the page is asked again at half the size, and
  the smaller size stays for the rest of the export; the fetch by `_id` halves its batch the same way.
- **Still open:** the key pages are still `skip` pages, so a very deep sort still reaches the limit and the
  reads still grow with depth. A range on the last key cannot follow the server's order (a filter reaches into
  arrays, the sort does not); the exact fix is a server-side cursor: petitan/IronBase#312.
- **Test double:** the fake server sorted booleans as equal; it now orders them as the engine does (`false`
  first). The sorted export test passed only by chance before; it now checks the whole order.
- Tests (each fails without its change, checked):
  - A sorted export of 1200 documents writes them in the sort order, whole; the key pages carry the projection
    and the sort, the fetches by `_id` 1000 and 200 ids.
  - A document deleted after its key was read is left out, the rest keep their order.

### Added — Tuti TUI: the filter suggests the fields the collection's schema declares (tuti-tui 0.3.516, mcp-server 1.0.704)

- **Fields from `schema_get`.** The filter builder suggested only the fields of the first 100 documents, so a
  field the collection's JSON Schema (`schema_set`) declares but no sampled document has yet could not be
  picked. It now also reads the schema: the keys of `properties`, dotted into nested objects
  (`address.city`); array `items` and `allOf` / `anyOf` / `oneOf` branches add their fields at the same path,
  as a filter reaches into array elements with dot notation. `$ref` is not followed, and nesting deeper than
  32 levels is not read. The two sources are merged and sorted.
- **A failed source is shown.** If the schema or the sample cannot be read (e.g. no permission for
  `schema_get`), the filter shows the error and still suggests the other source's fields.
- **Typed response:** `schema_get` answers with the shared `SchemaGetResponse` (`ironbase-mcp-types`). The wire
  format is unchanged: the response golden file now pins `schema_get` (no schema, nested schema, unknown
  collection, after removal) and `schema_set`, recorded before the change and unchanged after it.
- Tests (each fails without its change, checked):
  - The filter suggests a declared field that no document has, next to the documents' fields, and asks for
    the current collection's schema.
  - A schema that cannot be read shows the error and keeps the sampled fields.
  - Units: nested objects, array items and `anyOf` / `allOf` branches; a schema without `properties`;
    nesting beyond the limit stops there.

### Fixed — Tuti TUI: sorted document pages break ties by `_id`, and the page count is right or unknown (tuti-tui 0.3.515, mcp-server 1.0.703 — version only, for the release tag)

- **Sorted paging.** The list read sorted pages with skip/limit on the chosen sort alone. Documents with equal
  sort values have no fixed order between requests, so a page could repeat a document of the page before and
  miss another. Every page request now adds `_id: 1` as the last sort key (`sort_with_id_tiebreak`, which the
  export already used inline). A sort that names `_id` keeps its direction.
- **Totals.** A filtered list read the page with `find` and the number of matches with a separate `count`; an
  unfiltered one took the collection's count from a separate `collection_list`. A write between the two made the
  page count disagree with the page. Both now come from one `find` with `include_total: true` (the reload,
  with or without a filter, and applying the filter), and a response without `total` is an error, not 0. The
  server still reads the page and the total separately inside that one request, and the count does not observe
  cancellation: petitan/IronBase#309.
- **Unknown, not stale.** While another collection or filter loads, the old count still stood in the title
  ("oldal: 1/2" for a collection of five). After a load that failed it showed "oldal: 1/0". The title now
  shows "oldal: 1/?" unless the count was read for the current collection and filter, and an empty list that
  is loading says "Betöltés..." instead of "Nincs dokumentum".
- Tests (each fails without its change, checked):
  - A sorted reload sends `{"even": 1, "_id": 1}`.
  - A filtered reload with more matches than a page makes one `find` with `include_total`, no `count`, and
    takes its total; an unfiltered reload does the same.
  - The title shows `1/?` while the next collection loads and `1/1` (its own count) after; `1/?` after a
    failed load.
  - An empty list that is reloading shows the loading message.

### Fixed — auto-embed: dotted source and target fields are paths on every write (#296) (mcp-server 1.0.702, ironbase 0.3.514)

- **Bug:** a dotted auto-embed field name was handled two ways, e.g. `target_field: "meta.emb"`.
  - `insert_one` / `insert_many` wrote the vector and its source hash as literal top-level keys: `{"meta.emb": [...], "meta.emb_source_hash": ...}`.
  - `update_one` / `update_many` wrote them at the path with `$set`: `{"meta": {"emb": [...]}}`.
  - An update after an insert therefore left two vectors in the document, the old one stale.
  - The vector index, queries (`{"meta.emb": {"$exists": ...}}`) and the TUI read the path, so they did not see the vectors that inserts wrote.
  - Inserts, the update re-embed and the backfill job also read a dotted `source_field` as a literal key, so `body.text` was never embedded from `{"body": {"text": ...}}`.
- **Root cause:** the insert paths (`apply_auto_embedding`, `handle_insert_many`) used `Value::get` / `Map::insert` with the whole field name. The update path wrote with `$set`, which reads a dot as a path.
- **Fix:** every auto-embed read and write goes through `value_utils::get_nested_value` / `set_nested_value`. A dot is a path, as in MongoDB and in `$set`.
  - Affected: insert, insert_many, upsert, the update re-embed (`refresh_auto_embeddings`), the backfill / re-embed job, and its cleanup of documents the new model cannot embed (`settle_failed_documents`). That cleanup looked for a literal key, found none, and kept the old-space vector.
  - A target path that runs through a non-object value cannot hold the vector, so the insert is not written and not reported as `auto_embedded`.
    - Through an array, a numeric part is an index. `set_nested_value` extends the array to it, so a huge index allocates without bound, and it drops the source hash next to it.
    - A scalar cannot hold a field.
  - `auto_embed_enable` rejects a `source_field` / `target_field` pair where one is a path above the other (`meta` and `meta.text`): writing the vector would replace the object that holds the source.
- **Also fixed — upsert:** the upsert path wrote only the target field, without the source hash (D4) or the re-embed shadow vector (D3).
  - It also addressed the new document by `upserted_id`, which is a string even for a numeric `_id`. The update matched nothing, so for such an `_id` the vector was never stored, yet the response said `auto_embedded: true`.
  - Reading the new document by that string also found a string `_id` of the same text (`"6"` next to a new `6`). The vector, computed from the other document's text, went there.
  - It now reads and writes the new document by its typed `_id` (the adapter's new internal `UpdateResult::upserted_doc_id`; the `upserted_id` response field is unchanged). It writes the vector, its hash and the shadow pair, and reports `auto_embedded` only when that write matched. An embedding or write failure is reported in `auto_embed_error` (it was dropped), like the update re-embed reports its own.
- **Existing data:** documents an older version inserted under a dotted target have no vector at the path.
  - Calling `auto_embed_enable` again with the same settings backfills them: it counts the documents whose path is missing and embeds them.
  - The old literal `"meta.emb"` keys stay in those documents. They are inert, since no query, index or update reads them.
  - Removing them would mean replacing the documents, which the update operators cannot do. They are left in place.
- **Unchanged:** field names without a dot behave as before.
- **Tests:** nine regression tests and two validation cases, all failing without the fix (checked by reverting the fix):
  - `inserts_write_a_dotted_target_at_its_path`: insert and insert_many; the vector index finds both documents
  - `an_update_replaces_the_inserted_dotted_vector`
  - `an_upsert_stores_the_hash_and_shadow_with_the_vector`
  - `a_dotted_target_under_a_scalar_is_not_reported_as_embedded`
  - `backfill_uses_dotted_source_and_target_paths`
  - `forced_reembed_removes_dotted_vectors_it_cannot_replace`
  - `an_upsert_embeds_its_own_document_beside_a_same_text_string_id`
  - `a_target_path_through_an_array_is_not_written`
  - `an_upsert_reports_its_embedding_error`
  - `auto_embed_enable_validate_messages`: a source and target that contain one another

### Fixed — Tuti TUI: the detail pane scrolls within the document, shows where it is, and jumps to the match (tuti-tui 0.3.513, mcp-server 1.0.701 — version only, for the release tag)

- **Bounded scrolling.** Down and PageDown scrolled without limit, and End scrolled by the line count, so the
  whole document left the pane and it showed nothing. The scroll now stops with the last row at the bottom of
  the pane, End goes to the last page, and a step up after many Downs moves the view at once. The bound is the
  pane's size at the last draw; a pane that grew shows the last page.
- **Rows, not lines.** The pane wrapped long values, but the scroll and the jump to a match counted unwrapped
  lines. The pane now wraps the document itself (per grapheme, by display width), and the scroll keys, the
  jump and the drawing share that layout (`DetailLayout`). The scroll is no longer cut to `u16`.
- **Position:** when the document does not fit, the bottom border shows the rows on screen
  ("1–26. sor / 63").
- **Jump to the match.** A match below long, wrapped values was off screen after the search. It now lands
  with three rows of context above. The current match is underlined, so `n` / `N` show a move between matches
  of one line without color too. The search runs on the text the pane draws (base64 values as their preview),
  so every match is where it is drawn.
- **Another document:** selecting another document kept the scroll and the matches of the one before (the
  title showed `[1/1]` and `n` jumped to the old lines). Another document now starts at its top, unsearched.
  A document is its collection and its content: the same `_id` in another collection, or the document after an
  edit, is another one. A search without matches in another document starts it at its top too.
- **A match deep in a wrapped value:** the jump goes to the row the match is on, not the first row of its line.
- **Case folding:** a line with a character whose lowercase form has another length (`İ` → `i̇`) lost its
  highlight. The search and the highlight now share one matcher (`find_matches`) that maps a match back to
  the bytes of the line.
- A pane with no inner rows shows no position.
- **CI:** rustls 0.23.48 deprecated `rustls::crypto::ring::default_provider` (no post-quantum key exchange), and
  `clippy -D warnings` failed on `mcp-server/src/http_server/tls.rs`. The server keeps ring: the call is marked
  `#[allow(deprecated)]`, the TLS behaviour does not change.
- Tests:
  - End shows the last page, Down and PageDown stop there, Up moves at once (through the key handler).
  - The position on the first and the last page, and none for a document that fits.
  - A match below wrapped values is on screen after the search.
  - Another selected document starts at the top without matches; so does the same `_id` in another
    collection, and another document after a search without matches.
  - A match deep in a long wrapped value is on screen after the search.
  - Units: wrapping by display width (wide and combined characters), cutting a highlighted line into rows
    keeps its text and colors, only the current match is underlined, matches survive case folding.
  - The seven screen tests fail without the change (checked).

### Added — Tuti TUI: the filter builder covers the server's field operators, OR groups, negation and value types (tuti-tui 0.3.512, mcp-server 1.0.700 — version only, for the release tag)

- **Operators:** besides the 10 the builder had, it now offers every field-level query operator of the server.
  - "ends with": escaped `$regex …$`
  - "not in list": `$nin`
  - "type is": `$type`
  - "length is": `$size`
  - "contains all": `$all`
  - "element matches": `$elemMatch`, a JSON condition
  - "regex": `$regex` as written
  - "similar to": `$fuzzy`
  - "text": `$text`

  Each form was checked to parse and match in the engine. `$and` / `$or` / `$nor` come from the grouping and
  negation below; `$expr` and `$**` are whole-query forms, written in the query editor.
- **OR groups and negation:** in the condition list, `o` makes the selected condition start a new OR group. The
  conditions of a group all hold, and one of the groups holds (`$or` of `$and`s). An "── VAGY ──" line marks the
  groups. `n` negates the selected condition (`$nor`, shown as "NEM").
- **Value type (Ctrl+T):** automatic (a JSON literal, otherwise text), text, or JSON. With text, `true` and `5`
  are matched as text. With JSON, any value can be given, arrays and objects too; for a list operator this means
  exact items, such as `["a,b", " 5"]`. A value that does not fit its operator (bad JSON, a `$size` that is not a
  count, an `$elemMatch` that is not an object) is not added: the error shows and the text stays for fixing,
  also on Ctrl+S.
- **Editing a condition** keeps it in its place, with its negation and its OR group: it stays in the list while
  edited and the edit replaces it. Before, it was removed and added back at the end without its flags, so a
  plain Enter on `a` of `a OR (b AND c)` gave `b AND c AND a`.
- **Moving a condition** keeps the OR boundaries in place: the condition changes group, and the groups keep their
  sizes. Before, moving the second condition of `a OR b` up hid its boundary on the first condition (`b AND a`).
  After a delete, the new first condition carries no boundary.
- **A sort alone:** Esc clears it, and the status says "Rendezés alkalmazva". `$type` also takes a BSON type number
  (`2`). The value-type mark shows only for the operators it affects.
- **Fixed — exact field name:** the field named exactly as typed is now the first suggestion. Before, Enter took
  the first match, so typing `name` with a `first_name` field gave `first_name`.
- **Fixed — sort alone:** a sort without conditions applies, showing every document in that order and dropping
  an active filter. Before, it reported "add a condition".
- Tests:
  - The query of every new operator, and their errors.
  - Value types and lists.
  - OR groups and negation.
  - A condition that does not fit is not added.
  - The exact field is suggested first.
  - A sort applies without conditions, through the key handler, with the `find` it sends.
  - The `o` / `n` / Ctrl+T keys and the rendered OR and NOT marks.
  - Ctrl+S with a condition that does not fit.
  - The two fixes are mutation-checked: each fails without its fix.

### Fixed — Tuti TUI: the CSV export lost fields and split rows; the export reads by `_id` ranges (tuti-tui 0.3.511, mcp-server 1.0.699 — version only, for the release tag)

- **CSV fields missing.** The header was taken from the first 100 documents, so a field that first appeared later
  was missing from the header and from every row. The rows now go to a JSON-lines spool file next to the target
  while the names of every field are gathered. Then the header and the rows are written. Only the field names are
  held in memory, and the documents are read once.
- **CSV rows split.** Only strings were quoted: an array or object value (`[1,2]`, `{"a":1}`) put its commas into
  the row. Every field is now quoted when it holds a comma, a quote or a line break, with quotes doubled
  (RFC 4180). Arrays and objects are JSON in one field.
- **Paging by `_id` ranges.** Without a sort, the export no longer steps over a growing `skip` (each page re-read
  everything before it). It reads `_id > last` ranges sorted by `_id`, one pass per `_id` type: number, then
  string, the only `_id` types. A pass per type is needed because a comparison matches only values of one type, as
  in MongoDB. A short page ends its pass without one more empty request.
- **Sorted export.** With the list's sort, the pages still use `skip`, now with `_id` breaking ties, so a page
  boundary inside equal values neither repeats nor skips a document.
- The export code moved out of `app.rs` into `export.rs`.
- Tests:
  - A field first appearing at document 1201 is in the header and its row.
  - Arrays, objects and quotes are quoted.
  - 2500 number `_id`s and 2 string `_id`s are all exported, with no `skip`.
  - A sorted export of 1200 documents has every document once, and `_id` is in its sort.
  - All four fail on the old code (checked). The test server learned `$and`, `$type`, `$gt` and multi-key sorts.

### Fixed — Tuti TUI: saving an edited document no longer keeps a stale vector, overwrites others' changes or loses edits (tuti-tui 0.3.510, mcp-server 1.0.698)

- **Stale vector after an edit.** The editor saved the whole document with `$set`, its old auto-embedded vector
  included. The server takes a vector written by an update as the caller's own and does not re-embed
  (`reembed_config_for_update`), so changing the text kept the vector of the old text. A save now sends only the
  top-level fields that differ from the document as opened (`$set`) and the removed ones (`$unset`)
  (`InsertState::edit_diff`). The text changes, the vector is not sent, and the server re-embeds.
- **Server-managed fields are not in the editor:** the auto-embedding's vector, its `_source_hash`, and the
  `__next` shadow pair of a re-embed. They are named under the editor ("Rejtett, a szerver kezeli: …") and never
  sent, so they are neither overwritten nor removed. Their names are now defined once, in
  `ironbase_mcp_types::fields`, and used by the server and the TUI.
- A managed field inside an object (a dotted target such as `meta.emb`) is hidden too. An edit of that object sends
  its changed fields by path (`$set meta.tag`), because a `$set` of the whole object would write the old vector back
  or remove it.
- **The editor opens the document as the server has it now**, not the list's possibly older copy (`find` by
  `_id`, together with `auto_embed_status`).
- **Conflicts:** before saving, the document is read again. If another client changed a field being saved, the
  save warns with the field names and sends nothing; a second Ctrl+S overwrites. A change to another field is
  kept without a warning, because only the edited fields are sent. A document deleted meanwhile keeps the edit in
  the editor with an error.
- The `_id` cannot be changed by editing it.
- A save without a change sends nothing.
- **Unsaved changes:** Esc warns first; the second Esc discards them. This applies to new documents too. A
  conflict warning resets this, so the next Esc warns again instead of silently discarding the edit.
- Tests:
  - The old vector is not sent, and the managed fields are hidden.
  - The editor opens the current document.
  - A conflict warns, then overwrites; another field changed meanwhile is kept; Esc after a conflict warns again.
  - A nested managed field is hidden and its object is diffed by path.
  - A changed `_id` is rejected.
  - Esc with unsaved changes.
  - Mutation-checked: the old whole-document save, opening from the list, and closing on the first Esc each make a
    test fail.

### Fixed — Tuti TUI: filter values, literal "contains", script tags, narrow terminals (tuti-tui 0.3.509, mcp-server 1.0.697 — version only, for the release tag)

- **Filter: `007` became 7, `nan` / `inf` became `null`.** A filter value was typed by Rust's number parsing, which
  takes `007` and `+7` as 7 and `nan` / `inf` as floats JSON cannot hold (sent as `null`). A value is now typed only
  when it is a JSON literal (number, `true`, `false`, `null`, or a quoted string: `"5"` filters for the text 5,
  which had no way to be asked for); anything else is the text (`state/filter.rs`, `filter_value`).
- **Filter "contains" / "starts with" took the text as a regex:** `a.b` matched `axb`, and `(` made the query fail.
  The text is now escaped (`escape_regex`): only the characters special outside a class (`\\.+*?()|[]{}^$`), which
  are also the escapes the server's query planner reads as a literal prefix — escaping `-` too would have lost the
  index for a "starts with" such as `2024-01`. It stays a `$regex` — MongoDB's own
  operator — rather than IronBase's `$contains` / `$startsWith`, which are case-insensitive by default and would
  change what the filter finds (delegated decision: MongoDB compatibility, no new behavior).
- **Script tags: deleting the last tag selected the `[+]` button** instead of the tag before it, so a second `x`
  deleted nothing (`handlers/script.rs`).
- **Narrow terminals:**
  - The document table shows only the columns that fit at their narrowest. All six were drawn and squeezed: at
    80×24 the year showed as `18…`.
  - The delete confirmation is as high as its wrapped message needs, so the preview shows (a fixed 30% height showed
    about 38 characters of it at 80×24). The rows are counted by drawing the message off screen with ratatui's own
    wrapping (`drawn_rows`), not estimated. The dialog keeps its message's minimum of 3 rows: on a 20-row terminal
    the 30% dialog had left the buttons out. Uses `modals::render_modal_frame_rows`; the arithmetic saturates.
- **Cutting text with emoji:** `widgets::truncate_width` measures grapheme clusters as ratatui draws them. A
  per-character count made `❤️` sequences wider than the limit and could split a ZWJ family emoji. This adds
  `unicode-segmentation` as a direct dependency; ratatui already uses it, so no new crate.
- **Detail pane:** an escaped quote (`\"`) inside a string ended the string's color; it is now part of the string.
- Tests:
  - Filter value typing and regex escaping.
  - Tag deletion.
  - 80×24 screens: the table shows fewer columns, and the confirmation shows the preview.
  - Grapheme cutting, and the escaped quote.
  - The dialog shows a message's end and its buttons (runs of spaces, a leading space, wide characters, a short and a
    huge screen).
  - Each fails without its fix (checked).

### Fixed — Tuti TUI: the detail pane's spacing, the document table's column widths, the delete confirmation (tuti-tui 0.3.508, mcp-server 1.0.696 — version only, for the release tag)

- **Detail pane: `"elérhető":true ,`.** The JSON highlighter printed `true` / `false` / `null` (and numbers) at
  once but the space before them only at the next punctuation, so `: true,` showed as `:true ,`. The gathered
  whitespace is now written before the token (`panes/detail.rs`, `flush_plain`). Also, a string counted as a key
  when a `:` came anywhere later on the line, so a value such as `"http://x"` got the key color; a key is now a
  string followed by `:`.
- **Document table: the title column was cut far too early.** Every column got the same width, and the width did
  not count the one-column space the table puts between columns, so the table squeezed all columns further (a title
  showed 5 characters while a year column had room to spare). Columns are now as wide as their widest value on the
  page; the room the short ones leave goes to the wide ones (`fit_widths`), and what is still left widens cut
  headers (`widen_headers`). Cutting counts terminal columns, not characters (`widgets::truncate_width`, shared by
  the table and the confirmation dialog).
- **Delete confirmation: the preview was cut off.** The document was shown as pretty-printed JSON, centered and
  unwrapped, in a dialog a few lines high: it ended after three or four fields without a sign of the cut, and a
  question wider than the dialog lost its end ("…kollekcióból?"). The preview is now one line (at most 200 columns)
  and the message wraps.
- Tests: a rendered screen (120 and 160 columns) shows the long title and the widened headers, the detail pane keeps
  `: true,`, the delete confirmation shows the whole question and the document (all three fail without the fix);
  unit tests for the highlighter, `fit_widths` and `widen_headers`.

### Changed — Tuti TUI: index creation, RAG import and export run in the background; Esc stops a modal's request (tuti-tui 0.3.507, mcp-server 1.0.695 — version only, for the release tag)

The slow requests of the modals blocked the screen until the server answered: creating a B+ tree or vector index
over a large collection, a RAG import (chunking + embedding), creating a RAG collection, the embedding test,
enabling auto-embed (the server probes the provider) and the export (many pages). They now run as background
tasks (`runtime::Slot::Modal`), like the searches (0.3.506):

- **Esc stops the open modal's request** and keeps the modal, which says "Megszakítva" / "Stopped"; the next Esc
  goes back or closes it as before (`App::stop_modal_task`). Before, Esc in the index or RAG creation form only
  left the form while the request kept running. The server is told (`notifications/cancelled`).
- **A write is never replaced:** writes run in their own slot (`Slot::ModalWrite`, `Tasks::spawn_write`). A second
  Enter while an index creation, import or export runs does not start another, and a search started meanwhile (RAG,
  vector) does not start, so it cannot stop the write; a write stops a running search of its modal.
- **No confirm dialog over a running request:** while a modal's request runs, `d`/`x` and the like open no confirm
  dialog (`App::open_confirm`). The dialog takes the modal's place, so the request's answer found no modal and the
  modal stayed loading after the dialog closed (also true of the 0.3.506 searches), and the confirmed action ran beside
  the request. Esc stops the request first.
- **Esc during an index creation** says the server may still have built it, and reloads the index list.
- **Export progress:** the export modal shows the documents written so far ("Exportálás: N / M dokumentum…"). A
  stopped or failed export removes its temp file (`TempFile` guard), and the target is replaced only by a complete
  export.
- **Fixed:** after creating a B+ tree index the modal's typed list (`index_entries`) was not refreshed, and the
  whole collection list and document page were reloaded for the index count; now the collection's index list is
  fetched once and both the modal and the collection's count show it. A failed vector-index list reload after a
  creation no longer leaves the modal loading forever.
- Tests: index creation is in the background and updates the list, its Esc stops it and keeps the form; RAG import
  in the background, Esc stops it, a search meanwhile does not stop it (fails without the guard); export shows its progress, a stopped export keeps the existing file, the temp
  file guard removes an unfinished file, each export has its own temp file; no confirm dialog opens over a running
  index creation (fails without the guard).

### Changed — Tuti TUI: the full-text, vector and RAG searches run in the background (tuti-tui 0.3.506, mcp-server 1.0.694 — version only, for the release tag)

The three searches blocked the screen until the server answered (a RAG search embeds the query first, which can
take seconds). They now run as background tasks (`runtime::Slot::Modal`): the modal keeps drawing its loading state,
a new search replaces a running one, and closing the modal stops its search (`App::close_modal`), so a modal
reopened before the answer came does not get the old search's results.

- Test: a search of a modal closed and reopened before its answer leaves the new modal empty (fails without the
  stop on close); a search waited for shows its results.

### Fixed — a cancelled request stops on the server, and a cancelled stdio request no longer garbles the next (tuti-tui 0.3.505, mcp-server 1.0.693)

- **MCP server: `notifications/cancelled` with a numeric `requestId`.** MCP's `RequestId` is a string or a number,
  but the HTTP server read it only as a string, so a client that numbers its requests (the TUI does) could not
  cancel any of them. A number is now matched by its decimal form, like the request's own id
  (`http_server::client::cancelled_request_id`; `request_id` is still accepted).
- **Tuti TUI: a dropped call tells the server.** When the TUI stops waiting for an answer (Esc on a running load, a
  newer load replacing it), it sends `notifications/cancelled` for that request (HTTP), so the server stops working
  on it instead of finishing a result nobody reads.
- **Tuti TUI: a cancelled stdio request no longer garbles the next one.** A stdio request and the reading of its
  answer are one exchange on the server's pipes; a caller that stopped waiting while a large request was being
  written left half a line behind, and the next request was appended to it: the server misread it and the TUI
  waited for an answer that never came (30 s timeout). The exchange now runs as a task of its own and is finished
  (its answer read and dropped) even when nobody waits for it.
- Tests: numeric and string `requestId`; a dropped call sends one `notifications/cancelled`, an answered one none;
  a request dropped while being written does not keep the next one from its answer (both TUI tests fail without
  the fix).

### Changed — Tuti TUI: the document list loads in the background (phase 5, first step) (tuti-tui 0.3.504, mcp-server 1.0.692 — version only, for the release tag)

Every network call blocked the screen until it returned: paging through a large or slow collection froze the TUI
for each page. The event loop now reads keys, background results and a 100 ms tick together (crossterm
`EventStream` + `tokio::select!`), and the document list's page loads run as background tasks.

- **`runtime::Tasks`:** a task does its calls with a clone of the client (`DbWrapper` / `McpClient` are `Clone`,
  sharing the connection) and returns an update that the loop applies to the `App`. One task per slot: a newer load
  replaces (aborts) the older, and a superseded task's late answer is dropped. A page whose view changed meanwhile
  (collection, filter, sort, position or page size) is not shown either.
- **Moved to the background:** the document page on collection switch, `↑`/`↓`, page up/down, start/end and on
  resize (`App::reload_documents`). Refreshes whose result their caller reports (`r`, Esc clearing the filter, the
  collection list) still wait, and supersede a running background load.
- **No action on the old page:** while a page loads, its rows are the previous page's, so nothing is selected (no
  row mark, empty detail pane, `e`/`d`/`y` find no document): a delete can never hit the row that was there before.
- **Esc stops a running load** (before clearing the filter); the list is then cleared (its rows would not match the
  position) and the status bar says how to reload. The status bar shows that a load runs.
- Tests: a newer task replaces the older, a cancelled task changes nothing, nothing is selected while a page loads,
  Esc stops a load, a page for another view is dropped; the key helpers of the tests wait for the background work a
  key started, like a user who waits for the screen.

### Changed — Tuti TUI: a modal's state lives with the open modal (phase 4: `OpenModal`) (tuti-tui 0.3.503, mcp-server 1.0.691 — version only, for the release tag)

`App` kept every modal's state in a field of its own (17 of them), alive whether the modal was open or not, next to
`modal: Option<Modal>` that said which one was open. Now the open modal is one value, `OpenModal`, that owns its
state: it is created when the modal opens and dropped when it closes. No change of behavior, except where noted.

- **Moved:** new collection, server info, update check, export, full-text, database, insert/edit, query builder,
  API keys, ACL, listeners, index, vector search, script and RAG. `OpenModal::Plain(kind)` is left for the modals
  without state of their own (help, actions menu, error details) and for search and filter: their state is view
  state kept in `App` on purpose (the search's `n`/`N` keep stepping after it closes; the filter's conditions
  come back when it reopens and are cleared on a collection switch).
- **Access:** `App::modal()` gives the open modal's kind, `open_modal()` / `open_modal_mut()` the value, and
  `export_state()` / `export_state_mut()` and so on each modal's state (one `modal_state!` macro). Code that also
  uses `App`'s other fields reaches the state with `state::open_state!(app, Variant)`, which borrows only
  `open_modal`, so `app.db` stays usable next to it.
- **Confirm dialog:** `OpenModal::Confirm { state, previous }` holds the modal it was opened from, as it was, and
  gives it back when it closes. It used to reopen the modal by kind only (`ConfirmState::return_to`, removed).
- **Collections pane index list:** it was the index modal's list too; it is now its own field
  (`App::collection_indexes`), refreshed with the collection and whenever the index modal reloads its list, so
  opening the index modal no longer blanks it until the list loads.
- **Late answers:** a server info or update check result arriving after the modal closed no longer writes into a
  hidden state: there is none.
- The export takes its collection and format as arguments instead of reading them from a field mid-export;
  `OpenModal` does not derive `Clone` (nothing cloned it).
- `set_modal(kind)` opens a modal with an empty state of its own (`OpenModal::new_default`), so no modal can be open
  without the state its keys and screen need (it would show nothing and not close); `close_confirm` leaves any
  other open modal alone.
- Tests: reopening starts empty; a late answer changes nothing; the confirm dialog gives back the modal under it
  as it was; closing the admin modals drops their state; the collections pane keeps the index list after the index
  modal closes; every modal opened by kind renders at every size and closes with Esc. The confirmed-action tests change the modal state under the open dialog to check that the call
  uses the names captured when it opened.

### Added — Tuti TUI: the selection shows without color, and `NO_COLOR` (tuti-tui 0.3.495, mcp-server 1.0.683 — version only, for the release tag)

Most lists, the confirmation buttons, the database mode, the vector and RAG tabs and the filter's operators showed
what is selected only by its color: on a monochrome terminal, for a color-blind user, or with colors off, the
confirmation dialog did not show whether Cancel or Delete was chosen.

- **A mark on the selected row** (`widgets::selection_mark` / `widgets::marked`): `▶ ` in front of the selected
  row of every list — documents, API keys, listeners, ACL rules, indexes, search, full-text, vector and RAG
  results, collections, models, jobs — and the same width of space in front of the others (rows that were
  indented by two spaces keep their width).
- **The chosen option in brackets** (`widgets::choice`): the confirmation buttons, the database open/create mode,
  the vector and RAG tabs and the filter's operators.
- **`NO_COLOR`** (https://no-color.org): set to any non-empty value, the TUI draws with the terminal's own colors
  only (`Theme::monochrome`); the marks and brackets carry the selection.
- Tests: the mark and the brackets, `NO_COLOR` without colors in any theme, and a rendered screen without colors
  that shows the selected document row and the preselected and the switched confirmation button.
- With this the plan's phase 3 (widgets, language layer, key map, theme) is complete.

### Fixed — Tuti TUI: every text color reads at WCAG AA contrast in every theme (tuti-tui 0.3.494, mcp-server 1.0.682 — version only, for the release tag)

Hints, key help, disabled items and dimmed labels (`muted`), borders and section labels (`secondary`) and, in the
light theme, the success, warning and error colors were below the 4.5:1 contrast the WCAG AA level asks for text
(down to 2.1:1: the light theme's warning orange on white, 2.7:1: the Ocean theme's hints). Each of the twelve
colors below the line is moved the least along its own hue — lighter on the dark themes, darker on the light one —
until it reads at 4.6:1; the colors above it, the backgrounds and the theme names are unchanged.

- A test computes the WCAG contrast of every text color (and of the header) against its background in all four
  themes, so a later color change cannot fall below 4.5:1 unnoticed; it fails with the old colors.
- Left for the next step of the plan: a marker on the selected row besides its color, and `NO_COLOR`.

### Changed — Tuti TUI: one key map for the main screen, the help and the actions menu (tuti-tui 0.3.493, mcp-server 1.0.681 — version only, for the release tag)

The main screen's keys were a hand-written `match` in the key handler, the help a separate hand-written list and the
actions menu a third one; they had drifted (the help listed `Enter` as „select”, which the main screen never handled,
and was Hungarian without accents). Now `crate::keymap` holds one table per place — `MAIN` for the main screen,
`ACTIONS_MENU` for the menu — with the action and its help section; the key handler resolves a key through it, the
help and the actions menu are generated from it, and the action texts come from the language layer.

- **A capital letter works with CapsLock:** a letter is matched by the character it produces, not by the Shift flag
  (`F`, `V`, `E`, `D`, `P`, `K`, `A`, `L`, `N` needed the Shift flag before, and did nothing with CapsLock on).
  The other modifiers are as strict as before (a capital letter with Ctrl or Alt does nothing, Ctrl+C is exactly
  Ctrl); Tab with the Shift flag — how the kitty keyboard protocol may send Shift+Tab — goes back a pane.
- A key shared by two actions is tried in order, the first one that applies wins (`e`: the error details while
  there is an error, else edit), so the behavior is unchanged; a test checks that no binding hides another.
- The actions menu and the main screen run the same `run_action`, so a menu entry does what its key does.
- The help lists the main screen's keys by section and points to each window's own key line; the windows' keys
  stay in their bottom line (the help's copies of the API key window's keys are gone).
- Tests: CapsLock letters, the fall-through of shared keys, Ctrl+C, unique menu keys, every binding in the help,
  every action translated; the existing handler tests pass unchanged.

### Changed — Tuti TUI: the key handlers' messages in both languages (tuti-tui 0.3.492, mcp-server 1.0.680 — version only, for the release tag)

The key handlers set their status, error and success messages from fixed strings that mixed English („Refresh
failed”, „Key copied to clipboard!”, „Listener 'web' replaced”) and Hungarian without accents („Frissites hiba”,
„Valassz ki egy kollekciot elobb!”, „A fajl nem letezik!”). They come from the language layer (`i18n::Messages`)
now: refresh, database open/create, filter, full-text, vector, RAG, script, server info, update check, API key,
ACL and listener messages.

- Failures name their operation through `Messages::failed(Op, …)`; new operations: loading the API keys, the ACL,
  the listeners, the models, the auto-embed status, the full-text indexes and the collections, reloading a list,
  connecting, checking for updates.
- The database switch reports which it did („Adatbázis megnyitva” / „Adatbázis létrehozva”) instead of a verb
  inserted into one sentence.
- Texts that come from the server (listener notes, auto-embed messages) are shown as the server sends them.
- Tests: every new text differs between the two languages, with exact English texts for the composed ones; the
  handler tests expect the Hungarian texts.
- Left: the actions menu and the help, generated from the central key map next.

### Changed — Tuti TUI: the ACL modal in both languages (tuti-tui 0.3.491, mcp-server 1.0.679 — version only, for the release tag)

The ACL modal was English only. Its titles, column headers, key hints, labels, confirmations and validation
messages take their texts from the language layer (`i18n::Messages`) now, and so does the message that refuses to
edit an ACL with rules the editor cannot represent. The principal types (`interface`, `apikey`, `ip`, `iprange`) and
the permission names in a rule (`read`, `write`, `admin`) are the server's terms and stay as they are.

- English counts use the singular for one („1 rule”, „1 rule will be applied”).
- Tests: every new text differs between the two languages, with exact English texts for the refusal and the save
  confirmation; the handler and ACL tests expect the Hungarian refusal.
- With this every modal but the actions menu and the help speaks both languages; those two are generated from the
  key map next, then the key handlers' messages follow.

### Changed — Tuti TUI: the script and RAG modals in both languages (tuti-tui 0.3.490, mcp-server 1.0.678 — version only, for the release tag)

The IronRhai script modal was Hungarian without accents („Uj script”, „Utolso futtas”, „Kod elonezet”), the RAG &
embedding modal English only. Both take their titles, tabs, key hints, labels and messages from the language layer
(`i18n::Messages`) now, including the RAG modal's rows built by helpers: the import result, the RAG collection and
model rows, the auto-embed and cache status, the test embedding and the job rows.

- English counts use the singular for one („1 chunk created”, „1 run”).
- Tests: every new text differs between the two languages; the English texts are checked to read as the RAG modal
  did before; the handler and RAG helper tests expect the Hungarian texts (the tests run in Hungarian).
- Left for the next PRs: the ACL modal and the key handlers' messages; the actions menu and the help are generated
  from the key map.

### Changed — Tuti TUI: the API key, listener, vector search and index modals in both languages (tuti-tui 0.3.489, mcp-server 1.0.677 — version only, for the release tag)

The API key, listener and vector search modals were English only, the index modal Hungarian without accents
(„Index kezeles”, „Meglevo indexek”) with English words mixed in („Analyze”, „Keys”, „Stale”). All four take
their titles, column headers, key hints, labels and messages from the language layer (`i18n::Messages`) now.

- The confirmations name the action in the sentence („Biztosan visszavonod a(z) „ci” API-kulcsot?”) instead of
  an English verb in capitals inserted into one template; deleting keeps the emphasis („TÖRLÖD” / „DELETE”).
- English counts use the singular for one („1 vector”, „1 stale index”, „[1 field]”).
- The sparse index hint says what it means: only the documents that have the field are indexed.
- Tests: every new text differs between the two languages, with exact expected texts for the confirmations,
  the vector index row and the counts; the vector index list test expects the Hungarian row.
- Left for the next PRs: the script, RAG and ACL modals and the key handlers' messages; the actions menu and the
  help are generated from the key map.

### Changed — Tuti TUI: the filter, query builder and server info in both languages (tuti-tui 0.3.488, mcp-server 1.0.676 — version only, for the release tag)

The visual filter, the query builder (with its templates and the query plan panel) and the server info take
their texts from the language layer (`i18n::Messages`), Hungarian with accents or English. Before, they were
fixed strings: Hungarian without accents („Szuro”, „Aktiv szurok”, „Query Epito”, „Osszes dokumentum”), and
English operator names and plan labels in a Hungarian screen („contains”, „starts with”, „Est. rows”).

- The filter operators with words („tartalmazza” / „contains”, „létezik” / „exists”, …), the sort direction,
  the query template names and the server info's tool categories come from the language layer; the operator
  symbols (`=`, `>=`, …) read the same in both. `QUERY_TEMPLATES` holds a `QueryTemplate` kind instead of a
  fixed name.
- The server info aligns its values whatever the length of the translated labels, and the query plan box keeps
  its width with a translated title.
- The filter's operator row starts later when it is wider than the field (longer labels, a narrow terminal), so
  the selected operator is always visible; before, the operators at the end were cut off.
- Tests: the new texts differ between the two languages (the symbols are the same), the plan box's top border is
  as wide as its bottom one in both languages; the handler tests compare against `t()`.
- Left for the next PRs: the API key, listener, vector, index, script, RAG and ACL modals and the key handlers'
  messages; the actions menu and the help are generated from the key map.

### Changed — Tuti TUI: the simpler modals in both languages (tuti-tui 0.3.487, mcp-server 1.0.675 — version only, for the release tag)

The error details, new collection, insert/edit document, update check, export, search, database open/create,
full-text search and every confirmation dialog take their titles, labels, key hints and messages from the
language layer (`i18n::Messages`), Hungarian with accents or English. Before, they were fixed Hungarian strings
written without accents („Uj Kollekcio”, „Biztosan torli a(z) … kollekciot?”, „Talalatok”).

- The key hints share one set of texts (`key_save`, `key_cancel`, `key_close`, …) and the field labels another
  (`label_error`, `label_name`, `label_path`, …), so the same key or field reads the same in every modal.
- The confirmations address the user the way the rest of the UI does („Biztosan törlöd …?”) and use
  Hungarian quotation marks.
- English counts use the singular for one („1 document”, „1 document will be deleted!”).
- `i18n::Messages` is sealed: only this crate's languages implement it, so a new text (a required method,
  which a language missing it does not compile without) cannot break another crate.
- Tests: every new fixed text differs between the two languages, plus the parameterized ones; the handler
  tests compare against `t()` instead of copies of the Hungarian strings.
- Left for the next PRs: the filter, query, server info, API key, listener, vector, index, script, RAG and
  ACL modals and the key handlers' messages; the actions menu and the help are generated from the key map.

### Changed — Tuti TUI: status and error messages in both languages (tuti-tui 0.3.486, mcp-server 1.0.674 — version only, for the release tag)

The status line, error bar and the modals' own error/success lines (set by `app.rs` and `state/`) now come from
the language layer (`i18n::Messages`) instead of fixed strings — Hungarian with accents (several were written
without them: „Nincs talalat”, „Frissites hiba”, „Kereses hiba”) or English in an otherwise Hungarian screen
(„Index '…' deleted!”, „Auto-embed disabled”, „Analyzing indexes...”, the RAG search summary).

- A failure names the operation the same way everywhere: `Messages::failed(Op, error)` —
  „Keresés sikertelen: …” / „Search failed: …” (23 operations), replacing the mixed „… hiba:”, „… sikertelen:”,
  „… error:” forms. Loading the indexes, creating a collection or an index and dropping an index name their
  operation too (they said only „Hiba: …”).
- A `search` answer in the context-block shape (not the document list the TUI asks for) is a translated error
  instead of the fixed English „search: expected documents, got a context block”.
- English counts use the singular for one („1 match”, „1 document exported”, „Found 1 result”).
- Tests: every new fixed text differs between the two languages, every operation has its own name, and the
  English RAG search summary matches the earlier text; the handler tests compare against `t()` instead of
  copies of the Hungarian strings.
- The modals' labels, hints and titles and the key handlers' messages follow in the next PRs.

### Fixed — Compaction: no partial copy left on a full disk, free space checked before and while copying (ironbase-core 0.3.485, mcp-server 1.0.673)

Compaction writes the compacted copy next to the database (`<db>.compact`) and swaps it in at the end, so
it needs free space about the size of the **live** data: up to the file's size again when little is garbage
(a 100 GB file with ~100 GB live data needs ~200 GB at the peak), about 1.5× when the automatic compaction
starts (at a bloat ratio of 2).

- **A partial copy was left behind:** when the disk filled up while copying (or any other write error in the
  copy phase), the error returned without removing `<db>.compact`. The disk stayed full, the database's own
  writes failed, and the automatic compaction, 30 minutes later, filled it again. Every early exit of the copy
  phase (and of its setup) now removes the partial copy; cancellation uses the same guard.
- **No free-space check:** compaction ran until the disk was full. Now every write of the compacted copy is
  checked first, with the bytes actually written — each chunk of documents (re-serialized, with the collection
  mark), each catch-up write of the documents changed meanwhile and the metadata block (hundreds of MB for
  millions of documents) — and the compaction stops before it would go below a reserve kept free for the
  database's own writes: a tenth of the file, at least 1 MB, at most 64 MB (`compaction_free_space_reserve`).
  Before it starts — before the index work, which an explicit compact spends minutes on, and before the
  metadata flush on the `StorageEngine` level — it checks that the reserve is free, and removes a `<db>.compact`
  left by an interrupted compaction, which would otherwise hold the space the new copy needs. The checks observe
  the free space; writes of the database itself made at the same time are what the reserve is for. There is no up-front refusal based on
  an estimated copy size: an estimate from the document counts takes, for example, a dropped collection's data
  for live and would refuse a compaction that needs almost no space.
- The error is an `Io` error of kind `StorageFull` ("not enough disk space for compaction (copying documents):
  X MB is free, Y MB is needed for the next write and Z MB must stay free for the database …"), so Python
  (`IOError`), C# (`IoError`) and the MCP job report it as an I/O error, as before; the database is unchanged.
  Where the free space cannot be read, this is logged once and the checks are skipped.
- The temp file's cleanup guard is dropped after the file is closed (Windows cannot remove an open file), is
  disarmed only after the copy has replaced the database (a failed rename no longer leaves the copy either),
  and logs a removal that fails, with the path. `CompactionSnapshot` and `CompactionScanResult` are unchanged.
- The compacted copy's size itself is unchanged; compacting in place (as MongoDB's WiredTiger does) or in
  segments would remove the need for the extra space, but changes the file format and is not part of this
  fix.

### Added — Tuti TUI: language layer, Hungarian with accents and English (ironbase-core 0.3.484)

Phase 3i of the Tuti TUI overhaul: the first part of the bilingual UI.

- **`i18n` module:** every text is a method of the `Messages` trait, implemented once per language (`Hu`,
  `En`): a language missing a text does not compile, and a text with values (page numbers, counts) takes them
  as typed arguments. `t()` gives the current language's texts.
- **Choosing the language:** `language = "hu"` or `"en"` in `config.toml`; unset (the default, and every
  existing config) follows the system (`LC_ALL`, `LC_MESSAGES`, `LANG`: Hungarian for `hu*`, English
  otherwise). An unset language is not written into the file. **This changes the default:** the UI was
  Hungarian for everyone; with an English or unset system locale (`C`, containers, Windows services) it is
  now English unless `language = "hu"` is set. The value is read in any letter case; an unknown one counts as
  unset (logged) instead of making the whole config unreadable.
- **Translated in this step:** the header (database, pane name), the command bar and its error line, the
  collections, indexes, documents and detail panes. Until now they mixed English ("Collections", "Quit")
  with unaccented Hungarian ("Reszletek", "Valassz kollekciot", "Sugo"); the Hungarian texts are now
  accented. The modals, and the status and error messages (e.g. "Kollekcio betoltes hiba", "(nincs)" for no
  database), follow in the next steps; until then they stay Hungarian in the English UI too.
- **Narrow terminals:** the header starts with the connection type (`[EXT]` is a warning: a longer database
  name or translation cut it off at 80 columns), and the command bar shows the error / status before the key
  hints (the error was cut off at 120 columns once the hints got longer).

### Fixed — Tuti TUI: pasting goes into the focused input in one piece (ironbase-core 0.3.483)

Phase 3h of the Tuti TUI overhaul: the terminal's bracketed paste is on.

- **A paste was typed key by key:** each line break of it was an Enter, so pasting into the RAG search, the
  filter or a form ran the search or the action once per line, and every character also reached keys that
  are commands outside a text input (e.g. `d` in a list). Now a paste arrives as one event and goes into the
  focused input only: a multi-line editor (document, query, script, RAG content) keeps its lines; a
  single-line input gets one line (line breaks, `\r\n`, `\n` or a bare `\r` as many terminals send them, and
  tabs become spaces); a number field (vector dimension, RAG chunk size and overlap) takes its digits; the new
  collection name keeps only the characters it accepts. With no focused input, or no modal, the paste is
  dropped. (On Windows the console still delivers a paste as keys.)
- A panic now also turns bracketed paste off, with raw mode and the screen.
- **Number fields overflowed:** typing many digits into the vector dimension or the RAG chunk size / overlap
  overflowed `usize` (a panic in a debug build, a wrapped-around number in a release build); they now stop
  at the largest value.
- Keys and pastes reach an input through one entry point, `widgets::Input` (a key or a pasted text) with
  `TextInput::apply` / `TextArea::apply`: every state's editing method takes it, so a paste follows the same
  focus rules and side effects (suggestions, the changed flag, error clearing) as typing. The API key,
  listener, search, vector, ACL and index states got the method; their focus checks moved there from the key
  handlers.

### Fixed — Tuti TUI: one multi-line editor for the document, query, script and RAG content (ironbase-core 0.3.482)

Phase 3g of the Tuti TUI overhaul: `widgets::TextArea`, a multi-line editor whose lines are `TextInput`s,
replaces the three hand-written editors (document insert / edit, query, IronRhai script) and the RAG import
content string.

- **Document and query editors:** Delete, Home / End, PageUp / PageDown, Ctrl+Home / End and the readline keys
  Ctrl+A / U / W did nothing (Ctrl+E is the query's explain and Ctrl+J / K its result keys, as before); they now
  work, with the terminal's cursor instead of a drawn `│`. A long line scrolls sideways instead of being cut.
- **Script editor:** the same keys, the Rhai highlighting is kept; the view no longer stays at the top when the
  cursor moves below it. The line numbers lose their `|` separator, like the other editors.
- **RAG import content:** typed at the cursor (it took characters only at its end) and shown as an editor
  instead of a wrapped preview cut at 500 characters. Enter still starts the import, so line breaks come from
  pasting, which the next phase turns on.
- A loaded script keeps a trailing line break (it was dropped on load and then on save).
- From line 1000 on the line numbers are as wide as needed (they pushed the text one column right of the
  three-digit gutter); the Rhai highlighter sees the whole line, also when the view is scrolled sideways; the
  terminal's cursor is not shown through the query templates, a script confirmation or the loading box.
- The three editors' state lose their `lines` / `cursor_line` / `cursor_col` (and the script's `scroll_offset`)
  and their eight copied editing methods each.

### Fixed — Tuti TUI: the RAG modal's single-line inputs edit at the cursor (ironbase-core 0.3.481)

Phase 3f of the Tuti TUI overhaul: every single-line input the TUI types into now uses the shared `TextInput`.

- **RAG search query, import title, the create form's collection name, embedding field and text field, the
  embed test text:** they took characters only at their end (`push` / `pop`); the arrows, Home / End and
  Delete did nothing, and a Ctrl chord was dropped. They now edit at the cursor, with the readline keys and the
  terminal's cursor instead of a drawn `|`; a long value scrolls in its box. An edit clears the error, as
  typing did. Up / Down and Ctrl+J / K still move in the search results, Space still toggles the provider and
  the language; the import content (multi-line) is unchanged until the `TextArea`.
- On the search tab Ctrl+K moves up in the results while there are any, as in the fulltext and vector
  modals; with no results it deletes to the end of the query.
- `TextInput::render_with_placeholder` draws the placeholder while an input is empty, focused too (the
  terminal's cursor at its start); the filter and RAG modals use it, so their hints stay visible.
- The RAG import tab's and create form's help said `[Ctrl+Tab] Fields`; the fields move with Tab (terminals
  do not send Ctrl+Tab), and the help now says so.

### Fixed — Tuti TUI: the filter's field and value inputs edit at the cursor (ironbase-core 0.3.480)

Phase 3e of the Tuti TUI overhaul.

- **Filter field name and value:** Delete did nothing and a Ctrl chord was dropped; they now use the shared
  `TextInput` (Delete, readline keys Ctrl+A / E / U / K / W, the terminal's cursor instead of a drawn `|`, a
  long value scrolls in its box). Every edit of the field name, Ctrl+U / K / W too, refreshes the suggestions.
  Left / Right still pick the operator and the sort field when those have the focus; the placeholders stay.
- **Adding a condition** left the suggestion list of the previous field: Tab or Enter on the next, empty field
  name applied one of those matches. The list now restarts from all the fields.
- The filter state's two cursor fields and its six per-field editing methods are gone.

### Fixed — Tuti TUI: the script name, description, tag and params fields edit at the cursor (ironbase-core 0.3.479)

Phase 3d of the Tuti TUI overhaul.

- **Script name, description, the tag being typed and the params:** Home / End and Delete did nothing, the tag
  took characters only at its end, and a Ctrl chord typed its letter. They now use the shared `TextInput`
  (readline keys, the terminal's cursor; the tag's cursor sits inside its chip). Editing the name or the
  description still marks the script changed; the params do not. The script state's three cursor fields and
  the focus branches of the code editor's editing methods for these fields are gone.
- **A half-typed tag** stayed in the tag input across leaving the editor, switching to an inline script or
  moving the focus, and reappeared on the next `[+]`; with the terminal cursor now in its chip, it would have
  put the cursor in the tags row while the code editor had the focus. Leaving the tag field, the editor or
  the mode now drops it.
- `TextInput::render_labeled` draws a label and the input beside it: the database, new collection, export,
  index and ACL modals each laid this out by hand and now use it.

### Fixed — Tuti TUI: the API key, ACL, listener and vector inputs edit at the cursor (ironbase-core 0.3.478)

Phase 3c of the Tuti TUI overhaul: four more modals use the shared `TextInput`.

- **API key name, ACL principal value, listener id and bind address, vector index field and query vector:**
  they took characters only at their end (`push` / `pop`); the arrows, Home / End and Delete did nothing, and
  a Ctrl chord typed its letter. They now edit at the cursor, with the readline keys and the terminal's cursor.
- **The query vector** was shown cut after 50 characters (with "..."), the cursor out of sight; a long
  vector now scrolls in its field.
- The ACL editor keeps its rules as data: the typed value lives in the modal's input and is mirrored into
  the rule being added (a new rule, or a principal type switch, resets the input to the type's default).
- In the vector search tab Up / Down, `j` / `k` and Ctrl+J / Ctrl+K stay the result keys (as in the fulltext
  modal), so the input's Ctrl+K does not apply there; the dimension field still takes digits only.

### Fixed — a multikey index counted a document once per key after a reopen (ironbase-core 0.3.477, mcp-server 1.0.672)

Found by the crash-recovery property test (`pbt_crash_recovery`) in CI.

- **Symptom:** an index on `o.x` created on an empty collection, then `{"o": {"x": [0, -1]}}`: after a
  reopen `count_documents({"o.x": {"$gt": -1.5}})` was 2 while `find` returned the one document (MCP `count`,
  Python / C# `count_documents` alike). After an update that brought the array, even without a reopen.
- **Root cause:** the stored index definition (`meta.indexes[].multikey`) was written when the index was
  created. A later write that made the index multikey set the flag in memory only; the catalog rebuild after
  a crash, the WAL replay and the batch update path (every `update`) did not set it at all. Loaded with the
  flag off, the index-based count counted entries, not documents.
- **Fix:** one detector, `BPlusTree::note_multikey`, on every path that adds a document's keys (insert,
  update, rebuild at open, catalog rebuild, WAL replay); every index flush first stores the in-memory flags
  in the collection metadata (`persist_multikey_flags`, after the pass's watermark is taken: every
  transaction the files cover has set its flags), so a stored index file never holds a multikey document
  without a stored flag. As in MongoDB, an index stays multikey once it is. No file format change.
  An existing database whose stored flag is already wrong keeps counting wrong until the index is rebuilt
  from the documents (an open without a usable index file, or dropping and re-creating the index) or a
  write puts an array on the indexed path.
- Regression tests: `tests/multikey_persistence_tests.rs` (reopen, crash, WAL replay, update; each fails
  without its part of the fix), `btree_replay_marks_the_index_multikey`, and the CI case in
  `pbt_crash_recovery.proptest-regressions`.

### Fixed — Tuti TUI: the export path, the index fields and the fulltext query edit at the cursor (ironbase-core 0.3.476)

Phase 3b of the Tuti TUI overhaul: three more inputs use the shared `TextInput`.

- **Export path and index field name(s):** they took characters only at their end (`push` / `pop`); the
  arrows, Home / End and Delete did nothing. They now edit at the cursor, with the readline keys and the
  terminal's cursor. The index fields are re-parsed on each change, as before; the export format switch
  still replaces the extension of the edited path. The export state's `editing_path` (always `true`) is gone.
- The log tests install their per-thread subscriber and then rebuild tracing's callsite interest cache: a
  callsite first hit by another test thread could keep an interest computed without the test's subscriber,
  and its debug lines were dropped (`test_admin_key_is_not_logged_at_debug_level` failed on Windows CI).
- **Fulltext query:** Home / End now move in the query (they did nothing); Ctrl+J / Ctrl+K stay the result
  list's keys.

### Changed — Tuti TUI: one shared text input, the terminal's own cursor (ironbase-core 0.3.475)

Phase 3a of the Tuti TUI overhaul: the first shared widget.

- **`widgets::TextInput`:** a single-line input with a char-index cursor (safe next to multi-byte
  characters), the editing keys (Backspace, Delete, arrows, Home / End) and the readline keys Ctrl+A / E / U
  / K / W, `insert_str` for pasted text (kept on one line), and rendering that scrolls a long value so the cursor stays
  visible (character widths from `unicode-width`, wide characters two columns) and puts the terminal's own
  cursor at the insertion point. Ctrl / Alt chords are not text (AltGr, reported as Ctrl+Alt, is).
- **The database path, the new collection name and the search field use it** (the three copies of the
  cursor logic are gone):
  - a Ctrl chord typed its letter into the field (the handlers ignored the modifiers): Ctrl+U put a "u"
    into the path; Ctrl+A / E / U / K / W now edit, other chords do nothing;
  - the cursor was a "|" drawn into the text; it is now the terminal cursor;
  - a path longer than the field was cut off at the right edge, the cursor out of sight; it now scrolls.
- The other modals' inputs follow in the next steps of phase 3. Paste (bracketed paste, `Event::Paste`
  into the focused input through `insert_str`, the collection name's character filter included) is wired
  once every input uses the widget: turned on earlier, a paste would be lost in the inputs not yet moved
  (until then a paste still arrives as separate keys, as before).

### Fixed — Tuti TUI connection: answers matched to their requests, server errors kept, re-initialize after a server restart (ironbase-core 0.3.474)

Phase 2i of the Tuti TUI overhaul (client protocol layer).

- **stdio: a late answer was read as the answer to the next request.** After a request timed out on the
  client (30 s), the server's late answer stayed in the pipe, and every later request read the answer to
  the one before. The transport now reads until the response carrying the request's id and skips any
  other line (a late answer, a notification, non-JSON output); an error without an id (`"id": null`, the
  server's answer when it cannot serialize its response) is taken as this request's error. The request and
  the reading of its answer are one exchange under one lock (the pipes were locked separately).
- **HTTP: the server's error was replaced by the status.** A tool timeout (504) and a failed request (500)
  come with a JSON-RPC error that names the cause and the remedy ("Operation timed out after 25 seconds …
  add 'limit' …"); the TUI showed only "HTTP error: 504 Gateway Timeout". The JSON-RPC error is now the
  answer; a non-2xx answer without one is still reported by its status.
- **After a server restart every call failed until the TUI was restarted.** The server keeps the
  initialized clients in memory and answers an unknown client with JSON-RPC `-32002` ("Server not
  initialized"). The client now initializes again and repeats the request once; any other JSON-RPC error is
  reported as before (`-32002` as a JSON-RPC error means only this: a tool's own errors come inside the
  tool result).

### Fixed — Tuti TUI script and API key screens; typed MCP responses for the script, API key and `db_open` tools (ironbase-core 0.3.473, mcp-server 1.0.671)

Phase 2h of the Tuti TUI overhaul. The server's response values are unchanged.

- **`ironbase-mcp-types` gains response types for the script, API key and `db_open` tools:** the twelve
  `script_*` tools, `admin_apikey_create` / `_list` / `_revoke` / `_delete` and `db_open`. The script
  metadata types (`Script`, `ScriptInfo`, `ScriptVersion`, `ScriptStats`, `ScriptResult`) move to the shared
  crate; the server re-exports them under their old paths and returns them as they are instead of rebuilding
  them field by field. An API key list entry is `ApiKeyEntry`; a revoke / delete answers the untagged
  `ApiKeyChangeResponse` (`Done` or `NotFound`, told apart by `success`). The response golden test grew from
  405 to 453 cases (recorded on the previous code; run times and keys are normalized, numbers to zero of
  their own kind) and every recorded response of the group round-trips through the shared types byte for
  byte.
- **`admin_apikey_list` and a stored key of another shape:** the collection's schema admits a negative
  integer `_id` (only a client writing `_system.api_keys` directly can store one). Such a key is still
  listed, as the auth cache accepts it, with id `0` and a logged warning (it was passed through raw); a
  field missing or of another type (possible only in a file written before the schema) reads as empty /
  `false`, with the same warning. It is not hidden: that would hide a live credential from the admin.
- **Tuti TUI script and API key screens:**
  - a script run shows the script's own run time on the server (it showed the round trip measured by the
    TUI);
  - a malformed script list or history entry is an error instead of a guess (a missing version showed as
    `v1`, a missing history entry was dropped silently);
  - a failed reload of the API key list after a revoke, delete or create is reported next to the change's
    own outcome instead of being ignored;
  - the hand-written script, API key and `db_open` calls of the client are gone; the screens call the typed
    tools.
- Known server behaviour, pinned by the golden test and not changed here: saving a new script version
  without `description` / `tags` clears them; `db_open` of the database already open answers "locked by
  another process".

### Fixed — Tuti TUI ACL and listener screens; typed MCP responses for the ACL and listener tools (ironbase-core 0.3.472, mcp-server 1.0.670)

Phase 2g of the Tuti TUI overhaul. The server's response values are unchanged, except for a stored ACL
document of another shape (see below).

- **`ironbase-mcp-types` gains response types for the ACL and listener tools:** `acl_list`, `acl_get`,
  `acl_set`, `acl_delete`, `acl_cleanup`, `listener_list`, `listener_get`, `listener_create`,
  `listener_delete`, `listener_enable`, `listener_disable` (markers added for the three argument-less
  ones). A stored ACL is `AclDocument` with `AclRule` / `AclPrincipal` (adjacently tagged, addresses as
  strings, as on the wire) / `AclPermissions`; a listener `ListenerInfo`. The server builds these
  responses from the shared structs; a stored ACL document now comes out in a fixed key order (it was
  the storage's hash-map order). The response golden test grew from 361 to 405 cases (recorded on the
  previous code with the stored ACL documents' keys sorted, then pinned in the new fixed order: values
  equal) and every recorded response of the group round-trips through the shared types byte for byte.
- **A stored ACL document of another shape** (only an embedded client writing `_system.acl` directly can
  store one; `acl_set` cannot) is skipped by `acl_list`, as the server's live ACL loader skips it and does
  not enforce it, with a logged warning, instead of being passed through raw; `acl_get` on its collection
  reports "Invalid stored ACL document". Unknown fields count as another shape: the typed tools would drop
  them, and a client saving the rules back would lose them.
- **Tuti TUI ACL and listener screens:**
  - deleting an ACL that does not exist says "ACL not found" (the TUI read `success`, always `true`);
  - a listener created over an existing id is reported as replaced, and every listener change shows the
    server's note that it takes effect on the next server start;
  - a failed reload of the ACL or listener list after a change is reported, next to the change's own
    outcome, instead of being ignored; "not found" reloads the stale list;
  - the ACL editor's representability check works on the typed rules: a stored rule of another shape
    is refused with the answer instead of being shown as a mangled rule.
- Known server behaviour, pinned by the golden test and not changed here: an `anyone` principal needs a
  dummy value (`anyone:x`) in `acl_set`; `acl_set` with an empty rule list fails the `_system.acl` schema
  ("minimum required is 1") instead of clearing the rules (use `acl_delete`).

### Fixed — the internal merge offset no longer reaches grouped results (ironbase-core 0.3.471, mcp-server 1.0.669)

- **`_merge_best_offset` left the engine.** The grouped merge kept a merged chunk's best-chunk offset in an
  internal `_merge_best_offset` key inside the chunk; only the MCP `search` contract stripped it (with every
  `_` key), so the Python `hybrid_search(group_by_document=True)` result carried it, and nothing kept
  `lift_common_fields` from lifting it to the group root. The offset is now the typed
  `DocGroup::best_offsets` (one per chunk, `0` when not merged), taken out of the chunks right after the merge;
  the MCP contract reads it from there. `DocGroup` gains the field (additive).

### Fixed — reading a missing collection's vector indexes no longer creates it (ironbase-core 0.3.470, mcp-server 1.0.668)

- **Five MCP tools created a missing collection as a side effect:** `index_list` / `index_stats` with
  `type: vector`, `vector_search`, `index_drop` (which tries the vector index) and `rag_collection_stats`.
  The adapter's vector functions (`vector_index_infos`, `vector_search*`, `drop_vector_index`) opened the
  collection with the creating accessor; they now use the non-creating one, as every other read does. These
  tools answer "Collection 'x' not found" like `find` and `index_list` (`vector_search` / `search` said "No
  vector index found …", `index_drop` "Index not found"); `rag_collection_stats` keeps answering with zero
  counts. Three response golden cases change accordingly. Writes (`index_create`, `schema_set`,
  `auto_embed_enable`) still create the collection, as MongoDB's `createIndex` does.

### Fixed — grouped search merges chunks under a projection (ironbase-core 0.3.469, mcp-server 1.0.667)

- **`group_by_document` search projected the chunks before merging them.** An inclusion projection
  without `doc_id` / `chunk_index` (e.g. `{"content": 1}`) left the merge nothing to group by: adjacent
  chunks came back unmerged, their overlap text twice. One without `start_char` / `end_char` (or an
  exclusion projection of them) merged without overlap trimming or gap separator. The merge's fields
  (`doc_id`, `chunk_index`, `start_char`, `end_char`, `table_header` and the text field) now survive the
  projection until the merge has read them and are removed after it unless the request kept them
  (`CollectionCore::hybrid_group_documents`; MCP `search`, Rhai `db_hybrid_search`, Python
  `hybrid_search`). An invalid projection is refused there as by `find`, before it is extended.
- **The chunk merge reads and writes a dot-path text field** (`body.text`) at its path. It looked the field up
  as a literal top-level key: the merged chunk got a `"body.text": ""` key and the chunks' text was lost.

### Fixed — merged chunks no longer glue words together (ironbase-core 0.3.468, mcp-server 1.0.666)

- **Adjacent chunk merge keeps the whitespace between chunks.** The chunker drops the whitespace between
  two chunks (`start_char` of the next above `end_char` of the previous) and the chunk documents do not
  keep it; `merge_adjacent_chunks` / `merge_adjacent_values` only handled overlap and joined chunks across
  such a gap without a separator ("várról.Második", table rows run together). The merge now puts a
  separator into the gap: a line break for a one-character gap (it keeps markdown headings, list items,
  code lines and table rows apart; between sentences it stands for the space), a paragraph break for a
  longer gap, with `\r\n` line ends in a CRLF text; nothing where chunks touch or overlap or the stored
  text keeps the whitespace. A grouped merge's best-chunk offset points past the separator, and its
  `MAX_MERGED_PASSAGE_CHARS` window counts the separator of each join across a gap. This changes the merged text
  of `search` (`merge_chunks`), `rag_chunks_load` and Rhai `db_hybrid_search`; two response golden cases
  (`rag_chunks_load`) change accordingly.

### Fixed — Tuti TUI RAG import and collection screens; typed MCP responses for the RAG tools (ironbase-core 0.3.467, mcp-server 1.0.665)

Phase 2f of the Tuti TUI overhaul. The server's response JSON is unchanged.

- **`ironbase-mcp-types` gains response types for the RAG tools:** `rag_collection_create`,
  `rag_document_import`, `rag_collection_stats`, `rag_chunks_load` and `embed_document`. The chunked
  imports answer in three shapes (imported, skipped for an existing `doc_id`, no chunks), shared as
  `ChunkImportSkipped` / `ChunkImportEmpty`; `rag_collection_stats` reports the shared vector and fulltext
  index types. `params::default_rag_language` is public. The server builds these responses from the shared
  structs; the response golden test grew from 321 to 361 cases (recorded on the previous code) and every
  recorded RAG response round-trips through the shared types byte for byte.
- **Tuti TUI RAG modal, Import and Collections tabs:**
  - the collection list and the stats message read the counts nested in `stats` and the provider in
    `config` (they showed `0 chunks | ?` and "0 source docs" for every collection);
  - the import reports the stored `doc_id`, the chunks created and replaced, a skipped `doc_id`, content
    without chunks and an ignored `language`, instead of "Import OK: N chunks" for all of them; a failed
    import no longer leaves the previous result on screen;
  - creating a RAG collection says which of its indexes already existed and the vector dimension,
    instead of "created!" (the server reports `collection_created: true` for an existing collection
    too, so the message does not claim either).
- Known server behaviour, pinned by the golden test and not changed here (the chunk merge separator is
  fixed in 0.3.468): `embed_document`
  reports `provider: null` when the default provider embedded the chunks, and its `inserted_ids` are
  strings; `rag_collection_stats` of a missing collection created it (fixed in 0.3.470) and answers
  with zero counts instead of an error;
  `rag_collection_create` always reports `collection_created: true`.

### Fixed — Tuti TUI embedding and job screens; embedding cache miss count; typed MCP responses for the embedding tools (ironbase-core 0.3.466, mcp-server 1.0.664)

Phase 2e of the Tuti TUI overhaul. The server's response JSON keeps its shape.

- **The embedding cache counts its misses.** `EmbeddingCache::get` returned early on an absent key without
  counting it (only an expired entry counted, and no caller used `record_miss`), so `embed_cache_stats`
  reported `misses: 0` and a 100% `hit_rate` after any hit. Every lookup that finds no vector now counts
  as a miss; the counts and rate of `embed_cache_stats` change accordingly.
- **`ironbase-mcp-types` gains response types for the embedding tools:** `embed_text`, `embed_batch`,
  `embed_models_list`, `embed_cache_stats`, `embed_cache_clear`, `auto_embed_enable`,
  `auto_embed_disable`, `auto_embed_status`, `embed_job_list`, `embed_job_status`, `embed_job_cancel`
  (markers added for the three argument-less ones). The job types (`JobInfo`, `JobStatus`, `JobType`),
  `CacheStats` and `ModelInfo` move there; the server re-exports them under their old paths. Responses
  whose shape depends on a flag (`enabled`, `found`, `success`) are enums told apart by the flag's value
  (`Flag<true>` / `Flag<false>`). The response golden test grew from 260 to 321 cases (recorded on the
  previous code, before the cache fix) and every recorded response of the group round-trips through the
  shared types byte for byte.
- **Tuti TUI RAG modal, Models and Jobs tabs** (all showed placeholders or wrong values):
  - the auto-embed panel reads the configuration nested in `config` (it showed `Enabled: - -> -`) and
    shows the target field, a pending re-embed and a removed provider;
  - the cache panel reads the nested `stats` (it always showed 0 entries) and does not multiply the hit
    rate, already a percentage, by 100 again; without a cache on the server it says so;
  - the test embedding shows the `vector` (it read `embedding`: "N/A") and the model;
  - the test embedding and auto-embed use the provider selected on the tab instead of a hard-coded
    `ollama` (an error on a server without it); the list is sorted by provider and shows the model;
  - enabling auto-embed reports what the server started (backfill job, re-embed) and its warning;
  - jobs show their id, state, collection and item counters (all were `?` or empty), newest first, and
    the selection stays on the same job across a refresh;
  - clearing a server without a cache, or cancelling a job that already finished, shows the server's
    reason as an error instead of "Cache cleared" / "Job … cancelled"; the job list is reloaded after a
    cancel and its failure is reported;
  - a failing provider list or auto-embed status is reported when the modal opens instead of being
    ignored ("Loading models..." forever).
- Known server quirks, pinned by the golden test and not changed here: `auto_embed_disable` succeeds for
  a collection without a configuration (or without the collection); the `embed_text` failure message
  repeats "Embedding failed:"; the "Provider not found. Available: [...]" error lists providers in
  hash-map order; `embed_job_list` with `active_only` lists running jobs only, not pending ones.

### Fixed — Tuti TUI search screens; typed MCP responses for the search tools (ironbase-core 0.3.465, mcp-server 1.0.663)

Phase 2d of the Tuti TUI overhaul. The server's response JSON is unchanged.

- **`ironbase-mcp-types` gains response types for the search tools:** `fulltext_search`, `fulltext_analyze`,
  `fuzzy_search`, `vector_search` and the hybrid `search` (verdict, documents or context block, the
  truncation flags `trimmed` / `dropped_due_to_budget` / `dropped_empty_documents`, diagnostics, `degraded`).
  Hit documents stay open JSON; scores and per-hit metadata are typed. The server builds these responses
  from the shared structs; the response golden test grew from 171 to 260 cases (recorded on the previous
  code) and every recorded search response round-trips through the shared types byte for byte.
- **A document's own fields named like the metadata do not break a client.** The server writes
  `_highlights` / `_highlight` only with `highlight: true`, lets a projected document `_score` win in
  `vector_search`, and writes `_score`, `_matched_tokens`, `_matched_value`, `relevance` and `passages`
  over a same-named document field in place. The hit types parse such values leniently: a metadata key
  without the engine's shape (a document's `_highlights: 5`, a `_highlight` other than the matched value
  in `<mark>`, a non-float `_score`) stays in the hit's document and the metadata is absent, instead of
  failing the whole result list (the TUI searches without highlight, so one such document broke its
  fulltext screen). `VectorSearchHit::score` is now `Option<f64>`: `None` for a NaN / infinite score
  (sent as `null`) or the document's own `_score`; the TUI shows "n/a". Ten golden cases pin these
  documents' wire format (unchanged), and they round-trip byte for byte.
- **Tuti TUI search screens:**
  - the RAG search tab's `Mode` and `RRF K` controls were silently ignored (the `search` tool is
    intent-only) and are removed; Tab now switches between the query and the limit;
  - results the server trimmed or dropped (context budget, documents without body text) are reported
    instead of "Found N results";
  - switching the fulltext field with Tab no longer leaves the previous field's results on screen (with a
    single indexed field Tab keeps them: the field does not change);
  - a failed RAG search no longer leaves the previous search's results and "Found … (trimmed …)" summary
    next to the error;
  - opening the fulltext search shows why the index listing failed instead of "Nincs fulltext index";
  - a full page of fulltext hits says "50+" (more may exist);
  - fulltext fields come from the index's `field`, not from parsing the index name.
- Known server quirks, pinned by the golden test and not changed here: a one-chunk document's own
  non-string `doc_id` field overrides the `doc_id` of a `search` hit (the shared type accepts any JSON
  there, so a client does not fail on it); `vector_search` puts `_score` first with a projection and last
  without; a missing collection in `search` / `vector_search` reports "No vector index".

### Fixed — Tuti TUI reports the real outcome of writes; typed MCP responses for the write tools (ironbase-core 0.3.464, mcp-server 1.0.662)

Phase 2c of the Tuti TUI overhaul. The server's response JSON is unchanged.

- **`ironbase-mcp-types` gains response types for the write and admin tools:** `insert_one`,
  `insert_many`, `update_one`, `update_many`, `delete_one`, `delete_many`, `collection_create`,
  `collection_drop`, `index_create` (an untagged enum over the B+ tree, compound, fulltext, fuzzy and vector
  variants), `index_drop` and `index_stats_refresh`.
- **`index_create` now has typed arguments** (`IndexCreateArgs`, routed by `type`; no or non-string `type`
  means B+ tree). The server parses through it, so the routing lives in one place; argument errors are
  unchanged.
- **The server builds these responses from the shared structs.** The response golden test grew from 40
  to 171 cases (recorded on the previous code; all pass there too). The write responses needed no
  normalisation.
- **Tuti TUI writes through the typed call** and now reports what the server actually did:
  - saving an unchanged document says "változatlan" instead of "frissítve";
  - a field removed in the editor is now actually removed (`$unset`; the editor only sent `$set`, so the
    removal was silently ignored);
  - a failed re-embed after an update is reported (the update is stored, the vector is stale);
  - the inserted `_id` is shown as sent, not JSON-quoted;
  - index creation names the index the server created;
  - a response of the wrong shape is an error instead of a silent success;
  - a successful vector index creation showed no message (it was cleared right after being set).

### Fixed — Tuti TUI shows real explain, index and server values; typed MCP responses for the read tools (ironbase-core 0.3.463, mcp-server 1.0.661)

Phase 2b of the Tuti TUI overhaul. The server's response JSON is unchanged.

- **`ironbase-mcp-types` gains response types** for `collection_list`, `find`, `count`, `index_list`,
  `index_stats`, `explain` and `db_stats` (`responses` module); each tool marker's `Resp` is now its
  struct. `index_list` is an untagged enum (its shape depends on `type`), `index_stats` is tagged by
  `type`, and the engine's query plan in `explain` stays open JSON with a typed `summary()` view.
- **The server builds these seven responses from the shared structs.** A new golden test
  (`mcp-server/tests/response_wire_golden.rs`, 40 cases) was recorded on the previous code and is
  reproduced byte for byte; it normalises only file sizes, paths, timestamps, the server version and
  hash-map ordering.
- **Tuti TUI reads them through one typed call** (`McpClient::call::<T>()`); a missing field is now an
  error instead of a silent `0` / `"?"`. Fixed with it:
  - the explain modal always showed "Unknown" (it read field names the server never sends); it now shows
    the plan, index, estimated rows, stage, cost and reason;
  - server info never showed index totals (now the engine's index count, with the vector indexes as a
    breakdown of it);
  - fuzzy indexes were missing from the index list (now shown as `[FZ]`);
  - vector index dimension showed 0 (`dimension` vs the server's `dim`) and the `dotproduct` metric was
    not recognised.
- The TUI test server now produces its canned answers from the same structs, so a test can no longer
  pin a response shape the real server does not send.

### Added — `ironbase-mcp-types`: shared MCP tool argument types (ironbase-core 0.3.462, mcp-server 1.0.660)

Phase 2a of the Tuti TUI overhaul. No change to the wire format or to server behaviour.

- **New workspace crate `ironbase-mcp-types`** (depends on `serde` and `serde_json` only): one definition
  of every MCP tool's arguments, for the server and for clients. It holds the 72 argument structs that
  lived in `mcp-server/src/tools/params.rs` and next to five handlers, the shared default constants, and
  a `Tool` trait (`NAME`, `Args`, `Resp`) with one marker type per tool that takes typed arguments (74).
  `Resp` is still `serde_json::Value`; typed responses follow per tool group.
- **The argument structs are now `Serialize` as well,** so a client can build requests from the same
  types the server parses. `None` fields are omitted (the server routes on field presence, so a client
  must never send `null`); round-trip tests cover every struct.
- **The server re-exports the moved items under their old paths** (`mcp_ironbase::tools::params::*`,
  `tools::defaults::*`); handler bodies are unchanged. `AutoEmbedEnableParams::validate` is now provided
  by the server trait `ValidateParams`.
- **Wire-format safety net:** `mcp-server/tests/params_wire_golden.rs` pins 239 argument-parsing cases
  over all 72 structs (parsed values and exact error code + message). The golden file was captured on
  the previous code and is byte-identical after the move.
- **`IndexListParams` carries the `type` selector** of `index_list` / `index_stats`, which the handlers
  used to read from the raw JSON; a non-string `type` is still ignored, as before.
- A server test asserts that every `Tool::NAME` is a registered tool and lists the 13 tools that have
  no typed arguments yet.

### Changed — Tuti TUI: ratatui 0.30, safer terminal lifecycle, file logging (ironbase-core 0.3.461, mcp-server 1.0.659)

Phase 1b of the Tuti TUI overhaul. The screens are byte-identical to the previous build.

- **ratatui 0.28 → 0.30 and crossterm 0.28 → 0.29.** `tuti-tui` now declares `rust-version = "1.88"`
  (required by ratatui 0.30).
- **Terminal lifecycle:** `ratatui::try_init` / `try_restore` replace the hand-written setup and panic
  hook. The terminal is restored on every exit path, including an error between setup and the event
  loop, and the configuration save and server shutdown still run if the restore itself fails.
- **Not a terminal:** when stdout is not a TTY, `tuti-tui` prints one line on stderr and exits with
  code 2 instead of failing in raw-mode setup. `--help` still works when piped.
- **Added: file logging.** Nothing is written to the screen. Default file:
  `<state dir>/ironbase-tui/tuti-tui.log` (`~/.local/state` on Linux, `~/Library/Application Support` on
  macOS, `%LOCALAPPDATA%` on Windows), mode 0600 on Unix, rotated to `.log.1` (also 0600) above 5 MB —
  at startup and while running; a rotation that fails never stops logging.
  New `--log-file <path>` flag; level through `TUTI_TUI_LOG` (`off`…`trace`, default `info`). Logged:
  startup, connect, every MCP tool call (name, duration, outcome), errors shown in the status bar (not
  yet the errors shown inside a modal window), config load/save, shutdown. Never logged: API key, admin
  key, tool results; tool arguments only at `debug`, with secret-looking fields masked (name contains
  `password`/`secret`/`token`/`authorization`/`apikey`/`adminkey`/`credential` or ends in `key`,
  ignoring case, `_` and `-`). Every logged error text and argument line is sanitised: the API key, the
  admin key and a key created in the session are masked wherever they occur, URLs lose their userinfo
  and query string (a secret in a URL *path* is not recognised), control characters are escaped (a
  server message cannot forge a log line). If the file cannot be opened the TUI starts without logging
  and says so once.
- **Fixed:** the remembered database (`last_db_path`) is no longer erased from the config when the
  session never opened one (terminal setup failed, or the connection failed).

### Changed — Tuti TUI: library/binary split, dead code removed, test harness (ironbase-core 0.3.460, mcp-server 1.0.658)

Phase 1a of the Tuti TUI overhaul. No user-visible behaviour change.

- **`tuti-tui` is now a library plus a thin binary.** The key handlers moved verbatim out of `main.rs`
  (3291 → 304 lines) into `src/handlers/`, one file per modal, behind a single `handlers::handle_key`
  entry, so tests can drive them.
- **The crate-wide `allow(dead_code)` / `allow(unused_imports)` are gone,** and the dead code they hid is
  deleted: unused client and wrapper methods, unused state helpers, the empty `widgets` module, the
  impl-less `Pane` trait, the unused `rhai` dependency, and the stale `ironbase-tui/Cargo.lock` (ignored
  by cargo since the crate joined the workspace).
- **`Config`:** the unused `anthropic_api_key` and `recipes_dir` fields are removed. A `config.toml` that
  still contains them loads unchanged (covered by a test).
- **Test support (`crate::testing`):** a scriptable in-memory MCP server with a call log, an `App` builder
  wired to it, key-press helpers and a `TestBackend` screen renderer.
- **Tests: 53 → 112.** The new ones pin current behaviour through the real handler entry: navigation,
  collection switch, delete with confirm, index drop (including the `_id` refusal), the execution of
  every confirmed action (vector index drop, script rollback, auto-embed disable, cache clear, job
  cancel), Shift+P ACL loading and refusal, database switch with a failing collection list, text entry,
  and a render smoke test for the main screen and modals at 120x36, 80x24 and 20x6.

### Fixed — Tuti TUI data-loss and wrong-display bugs; `_id` index can no longer be dropped (ironbase-core 0.3.459, mcp-server 1.0.657)

Phase 0 of the Tuti TUI overhaul: targeted safety fixes, no restructuring.

- **Core: the automatic `_id` index cannot be dropped.** `CollectionCore::drop_index` accepted
  `<collection>_id`; without that index every write path skipped the duplicate-`_id` check until the
  collection was reopened. It now fails with `cannot drop _id index` (MongoDB behaviour). Applies to
  the MCP `index_drop` tool, the script `db_drop_index` function and the Python/C# bindings.
- **TUI: destructive single-key actions ask first.** Dropping a B+ tree or vector index, script
  rollback, auto-embed disable, embed cache clear and embed job cancel open the confirm dialog, which
  names the target and returns to the modal it came from. Script delete/discard no longer treats Enter
  as "yes". The delete-document dialog names the collection.
- **TUI: Shift+P no longer overwrites a collection's ACL.** The editor loads the stored rules first
  (`acl_get` was parsed with the wrong shape) and refuses ACLs it cannot represent losslessly
  (`anyone`, unknown principals) instead of mangling them. A custom `*` ACL is editable.
- **TUI: the last row of every page was fetched but never drawn** (the table header was not counted);
  the fetch, scroll and render now share one row count, and the page indicator is correct.
- **TUI: collections are identified by name.** The list is sorted, and the selection is restored by
  name after every refresh; every way of switching collection clears the active filter and sort. A
  failed document refresh clears the list and reports the error instead of showing the previous
  collection's documents.
- **TUI: export follows the active filter and sort,** writes to a temporary file and renames it on
  success. The extension switch no longer rewrites a dot in a directory name.
- **TUI: text entry.** `j`/`k` can be typed in the fulltext and RAG search fields, capital `J`/`C` in the
  export path, `n`/`N` in the document search field (match navigation stays in the Detail pane); a
  successful action clears a stale error message.
- **TUI: panics fixed** — a non-ASCII character in the database path field, and terminals only a few
  rows high.
- **TUI: stdio mode shuts the server down gracefully** (closes stdin and waits) instead of killing it,
  which forced a WAL replay on the next start.
- **TUI: configuration.** An API key, `--insecure` or `--url` given on the command line or through the
  environment is no longer written to `config.toml`; the file is created with mode 0600 (Unix); a file that
  fails to parse is reported and left untouched.
- **TUI: mouse capture removed** (no mouse events were handled, and it blocked the terminal's own text
  selection). Help and README corrected (`Shift+D` drops a collection; package name `tuti-tui`; themes).

### Added — `$addFields` / `$set`, `$cond`, `$ifNull`, `$literal`; MongoDB limits (#127, #107, #248) (ironbase-core 0.3.458, mcp-server 1.0.656)

- **`$addFields` and its alias `$set` (#127),** with the expressions `$cond` (`[if, then, else]` or
  `{if, then, else}`, MongoDB truthiness), `$ifNull` (`[expr, ..., replacement]`) and `$literal`.
  - NULLS LAST works with MongoDB's own idiom, without a non-standard sort option:
    `{$addFields: {_r: {$cond: [{$ifNull: ["$date", false]}, 0, 1]}}}, {$sort: {_r: 1, date: 1}}`.
  - All existing `$project` expressions work too, as does a dotted target. A literal sets the field
    (`{a: 1}`). A missing source leaves the field missing and removes an existing value, as in
    MongoDB. A target together with its dotted descendant (`a`, `a.b`) is refused as a path
    collision. The MCP `aggregate` description lists the new stages and expressions.
  - It is a mode of `ProjectStage`, so every streaming, prefix and context path handles it like
    `$project`.
- **A `$count` after `$project` is no longer document-limited (#107).** It holds no document. The
  context path now uses the streaming `$group` mechanism (`enter_streaming_group`), so the deadline
  still applies; the plain path uses an unlimited counter. MongoDB has no document limit. A
  pipeline that materializes documents is still limited.
- **Collection names are at most 255 bytes (#248),** MongoDB's namespace limit, on create and on
  rename. An existing longer name stays usable.
- **`MAX_WAL_ENTRY_SIZE` is 3 × the maximum document plus a 1 MB envelope (193 MB) (#248).** An
  update entry also carries the `doc_id`, which is part of the document. With collection names
  bounded, every valid operation fits.


### Fixed — C#: collections release their native handle (#41) (ironbase-core 0.3.457, mcp-server 1.0.655)

- **`IronBaseCollection<T>` is `IDisposable`.** Its native handle sits in the existing, never-used
  `CollectionHandle` SafeHandle. `Dispose()` releases it, and so does the garbage collector for an
  undisposed collection. Before, every `GetCollection` call kept a native handle, and through it the
  whole `DatabaseCore`, alive until the process exited.
- After `Dispose()`, or after the client's `Dispose()`, a call throws `ObjectDisposedException`.
  Previously, use after the client's dispose reached Rust and failed with `DatabaseClosed`.
  There was no use-after-free: the Rust handle holds an `Arc`.
- Tests: `CollectionDisposeTests` (dispose, client dispose, 1000 undisposed collections released by
  the finalizer). The existing 169 C# tests pass.


### Fixed — document size in memory, persisted vector count, `$strLenCP`, `$count` (#43, #51, #59, #107) (ironbase-core 0.3.456, mcp-server 1.0.654)

- **`MemoryStorage` refuses a document over the 64 MB limit (#43),** like the file storage. A `$push`
  that grows a document past the limit is refused by both, and the stored document is unchanged. The
  five copies of the size check share one `storage::check_document_size`. No separate element-count
  cap: the byte limit bounds the array.
- **A write refused for its size leaves the indexes as they were (#43, review of #249).** Some write
  paths changed the indexes before the storage write: `update_many`, `insert_many` (Safe and raw),
  `update_one_raw` and `insert_one_raw`. A refused document left index entries that storage did not
  have. The file storage had this problem too. These paths now serialize and size-check first, then
  update the indexes, then write. The batch paths do this per chunk: a refused document stops the
  batch before its chunk touches an index. `storage::check_record_size` includes the `_collection`
  mark, so `MemoryStorage` and the pre-checks apply the same limit as the file record.
- **The persisted `vector_count` follows the index (#51).** It was written once at index creation
  (0 for an empty collection); only `list_vector_indexes` corrected it from memory. A checkpoint and
  every full index flush (close, drop, rename, compaction) now store the size of each loaded vector
  index (`record_vector_counts`).
- **`$strLenCP` in `$project` (#59):** the string length in code points (`"héllo"` → 5), from a
  field or a literal. A missing or non-string value gives `null`, like `$substr`. `$size` stays
  array-only, as in MongoDB. The Rhai part of #59 was a usage error: `db_find` returns
  `#{documents, count}`.
- **`$count` (#107):**
  - Its output field must not start with `$` or contain `.`, as in MongoDB.
  - The count-only fast path honours the pipeline deadline, like the streaming path. This includes
    the O(1), `_id` and exact-index counts, which returned before any check.
  - Every count path builds its result in one `count_output`.
  - The optimizer's write-only `GroupIdKind` / `AccumulatorKind` variants are collapsed to
    `Null`/`Other` and `Count`/`Other`.
  - Not changed: a `$count` after `$project` still counts against the no-`$match` document limit.


### Security — scripts: collection ACL, `eval` (#42, #40, #34) (ironbase-core 0.3.455, mcp-server 1.0.653)

- **The `db_*` functions of a script are checked against the collection ACL (#42).** `script_exec` /
  `script_run` are authorized on `_system.scripts` only, and the collections a script used were
  never checked. A localhost caller whose rights an ACL rule restricted, for example read-only on
  `audit_logs`, could still delete from it with `db_delete_many`. `execute_tool` now sets the caller
  and an ACL snapshot for the script run. Each of the 37 `db_*` functions checks its collection with
  the permission of the MCP tool it corresponds to (`db_find` → `find`, `db_delete_many` →
  `delete_many`, `db_create_index` → `index_create`, …). A denied call returns
  `"Error: Access denied: …"`, like the other `db_*` errors. Without a service context (stdio,
  internal runs) nothing is checked, like direct tool calls on those paths.
- **`eval` is disabled in scripts (#40).** Recursion and expression nesting already stop with an
  error at Rhai's limits; fixed higher values overflowed the native stack of a debug-build thread, so
  those limits stay. The operation, time, size and memory limits come from the October audit (M4, M5).
- **Removed: the transitional `dedup_threshold` rejection** in the `db_hybrid_search` options (#34).
  MMR is configured with `deduplicate` / `mmr_lambda`.


### Fixed — updating a document over ~32 MB made the database unopenable (#246) (ironbase-core 0.3.454, mcp-server 1.0.652)

- **An update's WAL record holds the old and the new document**, because recovery removes the old
  index keys taken from the old document. The WAL entry limit was 64 MB, the same as one document.
  Updating a document over ~32 MB therefore wrote a record that the reader rejects: `close()` failed
  with `WALCorruption` and the database could not be reopened. Repeated `$push` past ~32 MB hit the
  same limit.
- `MAX_WAL_ENTRY_SIZE` is now two maximum documents plus a 1 MB envelope (129 MB).
- `WriteAheadLog::append` refuses an entry over the limit before writing anything, so an unreadable
  record can no longer be written.
- Regression tests: `update_of_a_document_over_half_the_entry_limit_is_recoverable` (crash and clean
  close, indexed field) and `oversized_entry_is_refused_before_writing`.

### Added — eval: unanswerable-in-pool queries, batch judging, labels for `docs` (ironbase-core 0.3.453, mcp-server 1.0.651)

- **`measure_lanes.py` reports queries with no relevant document in the pool separately.** Every
  configuration scores nDCG 0 on such a query, so it is an abstention case, not a ranking one. These
  queries are left out of the specific / browse / all buckets.
- **`--judge-mode batch`** (`build_labels.py`, `measure_lanes.py`) judges through the Batches API at
  50% of the standard price, with up to 24 h latency. Pairs without a verdict are judged again by the
  next run.
- **`build_labels.py --collection`.** A first label set was built for the `docs` collection
  (150 queries, 118 answerable; curated: 87, 79 answerable). It is kept on the eval host only (below).
- **Removed — label sets are no longer committed.** The `labeled_*.json` files and the
  `labels_review.txt` / `review_unanswerable.txt` dumps hold real search queries and production
  document ids, some of them customer names, and the repository is public. They are now in
  `mcp-server/eval/.gitignore` with the batch state files and `lane_eval/`. They remain in the git
  history. The scripts still default to the same file names, so a host that keeps its local
  copies runs as before.
- **Fixed — the judge's API address is one setting.** `ANTHROPIC_BASE_URL` is read in
  `build_labels.py` and shared by `measure_lanes.py`. Before, `build_labels.py` and the batch path
  always called `api.anthropic.com`, bypassing a proxy that the per-request judge of
  `measure_lanes.py` used.
- The unanswerable-in-pool section is in English like the rest of the report, and now says
  "the buckets below".
- **Review fixes (#245):**
  - Every judge call uses temperature 0.
  - Batch API calls retry on network errors and on 429/5xx.
  - A submitted batch's id is saved: `batch_pending.json` in the `--out-dir`, or `<--out>.batch.json`.
    A rerun with the same requests resumes that batch instead of paying for it again.
  - An empty batch is not submitted.
  - `build_labels.py --out` defaults to `labeled_<collection>.json`, so a `docs` run no longer
    overwrites the `rdocs` labels.
  - When both retrieval lanes fail for a query, `build_labels.py` stops instead of dropping the query.
  - A query with no YES verdict but some verdicts missing is labelled `answerable: null` (undecided),
    not unanswerable, and `run_eval.py` skips it.
  - `measure_lanes.py` shows the unjudged pairs of an unanswerable-in-pool query.
  - The verdict and document-text caches are keyed by collection. `rdocs` keeps its old keys, so
    existing caches stay valid.
  - A plain-HTTP `ANTHROPIC_BASE_URL` to another host prints a warning: the API key and the
    prompts are sent unencrypted unless a VPN carries them. HTTPS and loopback addresses are quiet.

### Added — recall vs ordering in the lane comparison (ironbase-core 0.3.452, mcp-server 1.0.650)

`mcp-server/eval/measure_lanes.py` answers whether a better ordering (a reranker) or a better
recall would gain more:

- The BM25, vector and mirror configurations also run `--deep-k` deep (default 50), and their deep
  lists join the judging pool.
- A new report table puts each relevant document in one of four places:
  - in mirror's top-k;
  - in a deep lane's top-k but not mirror's, where the fusion ranks it lower;
  - only deeper in a lane's candidates, which a better ordering could bring up;
  - in no lane's candidates, which is a recall loss.
- The table also shows which deep single lane reached each document: BM25 only, vector only, both
  or neither.
- Recall@k now counts the deeper pool's relevant documents too, so it reads lower than in earlier
  reports with the same labels.
- `--deep-k <= --k` turns the split off.
- The selftest covers the split and the pool.

### Changed — hybrid search and RAG import in the engine; Python API (ironbase-core 0.3.451, mcp-server 1.0.649)

Completes `docs/MCP_TO_CORE_PLAN.md` (points 3 and 4).

- **Fixed — the periodic checkpoint never shortened the WAL (since v1.0.557).** It flushes only the
  B+ tree indexes, and the WAL clear keeps the transactions after `index_flush_watermark`, which only
  a full index flush advanced (close, compaction, `checkpoint()`). The WAL therefore grew between
  full flushes even when every index was up to date. `flush_btree_indexes_counted` now advances the
  watermark when no fulltext, fuzzy or vector index is dirty after the pass. A dirty one is flushed
  at close / compaction only, and still keeps its WAL entries for replay after a crash.
  - Found by the background-maintenance test, which had passed only by reading the WAL while
    `retain_after` truncated it before writing back the kept entries.
  - The test now checks the size after the maintenance stopped; two new tests cover both cases.

- **Hybrid retrieval in the engine:** `CollectionCore::hybrid_fuse(&HybridQuery, ctx)` (document-level
  AND, vector + fulltext lanes, weighted RRF, rerank, per-document cap, adjacent-chunk merge, MMR)
  and `hybrid_group_documents` (two-phase grouping, `lift_common_fields`).
  - `HybridQuery` carries the resolved query vector, fields and weights.
  - `CollectionCore::fulltext_document_scope` is the shared document-level AND orchestration (fulltext
    tool, hybrid search, Rhai `db_fulltext_search`, which now reports its errors).
  - The MCP keeps the resolution (weights, embedding, RAG config, shadow re-embed index).
  - A 240-case golden comparison (10 queries × 24 parameter combinations, flat and grouped) gives
    identical output before and after the move.
- **One projection:** the hybrid search projects like `find` (dot notation; a mixed include/exclude
  projection is refused). The second, top-level-only `apply_projection` is gone.
- **Chunking behind the `rag` feature:** `ironbase_core::chunking`. `text-splitter` is only a
  dependency with `rag`; the MCP server and the Python binding enable it.
  - `chunking::import` provides `build_chunk_documents`, replacing three MCP copies.
  - It also provides the idempotent `import_chunks` / `should_skip_before_embedding` over a
    `ChunkStore` trait (`DatabaseCore`, MCP adapter), plus `IfExists`, `RESERVED_METADATA_KEYS` and
    `check_embedding_dimensions`.
- **Python:**
  - `Collection.create_vector_index(field, dimensions, metric)`;
  - `vector_search(field, vector, limit, filter)`;
  - `hybrid_search(query, vector=None, ...)`: flat results with score fields, or grouped;
  - `ironbase.chunk_text(...)`;
  - `Collection.rag_import(text, embed=None, ...)`: idempotent per `doc_id`. Embeddings whose
    dimension does not match the field's vector index are refused before the stored chunks are
    replaced.
  - Tests: `test_vector_hybrid.py`, `test_rag_import.py`.
- `DistanceMetric` implements `FromStr` (shared by the binding and the MCP adapter).
- `FusedResult::write_score_fields` is the one score shape (grouping, Rhai, Python).
- `just test-core` / `run_dev_checks` run the core tests with `--features rag`.

### Changed — search logic moves from the MCP server into the engine (ironbase-core 0.3.450, mcp-server 1.0.648)

Plan: `docs/MCP_TO_CORE_PLAN.md` (decisions D1–D5 approved).

- **Document-level AND in the engine:** `CollectionCore::fulltext_qualify_documents(fields, query)
  -> DocumentQualification` (`NotRequired`, or the qualifying ids keyed on `doc_id` for RAG
  indexes and `_id` otherwise; several fields union; `to_filter()`). It replaces the MCP copy
  (adapter fast path, `fusion.rs` posting-list and `find` fallbacks, multi-field union) and the
  Rhai `db_fulltext_search` call, and runs under one index read lock. The `find` fallback was
  unreachable (`parent_doc_id_field` is never set) and is gone. **Removed public API:** the six
  `CollectionCore::fulltext_*` primitives that only served the MCP copy
  (`fulltext_tokenize_query`, `…_token_posting_counts`, `…_token_chunk_ids`,
  `…_resolve_chunk_doc_ids`, `…_has_chunk_doc_mapping`, `…_has_parent_doc_id_field`).
- **`ironbase_core::search::hybrid`:** `FusedResult`, `rerank_results`,
  `merge_adjacent_chunks`/`merge_adjacent_values`, `mmr_reorder`, `apply_projection`,
  `id_to_string` moved unchanged from mcp-server `tools/fusion.rs` with their 30 tests.
- Removed the dead mcp-server query preprocessor (`tools/preprocessing/`, 569 lines, no caller).

### Changed — background maintenance moved into the engine (ironbase-core 0.3.449, mcp-server 1.0.647)

- New `ironbase_core::spawn_maintenance(target, MaintenanceConfig)`
  (`database/background.rs`): one scheduler for the periodic checkpoint (60 s:
  B+ tree indexes, metadata, WAL — `DatabaseCore::periodic_checkpoint`) and
  bloat-based compaction (`AutoCompactPolicy`, same defaults as the server's
  `[compaction]` section: 2.0×, ≥100 MB, checked every 5 min, 30 min cooldown).
  `MaintenanceTarget` is implemented by `DatabaseCore` (embedded: compaction runs
  on the maintenance thread) and by the MCP `compaction::ServerMaintenance`
  (compaction as a job). `MaintenanceHandle::stop` cancels a running compaction.
- MCP: HTTP and stdio mode start the same maintenance and stop it **before**
  `close()`. Fixed: stdio mode never ran the periodic checkpoint, so its WAL and
  dirty indexes were only written at shutdown.
- Python: `IronBase.start_maintenance(...)` / `stop_maintenance()`; `close()` stops it.
- `docs/MCP_TO_CORE_PLAN.md`: plan for moving qualification, hybrid search and
  chunking from the MCP server into the engine (awaiting decisions).

### Fixed — `search` dropped whole top-ranked documents to fit its context budget (mcp-server 1.0.646)

Documented in `docs/SEARCH_CONTEXT_BUDGET_BUG.md`. The grouped merge of
adjacent chunks had no size limit, so a table's consecutive matching chunks
became one passage of tens of thousands of characters; `search`'s 12 000-char
budget then left out the whole document while lower-ranked, shorter ones were
kept (62/62 labelled queries trimmed, 34/62 lost a relevant document; browse
nDCG@10 −0.14 against the same pipeline without the budget).

- A grouped merged passage holds at most 3 000 bytes, grown from its best chunk;
  the rest of the run stays in further passages. The best chunk's offset is
  kept internally. The flat merge (Rhai, `hybrid_search`) is unchanged.
- The response is always the top of the ranking: as many documents as fit at
  200 bytes each (the rest dropped from the end, `dropped_due_to_budget`), the
  budget shared max-min fairly, a long first passage shortened around its best
  chunk on character boundaries. The passages never exceed the budget.
- `measure_lanes.py`: `search` may be an order-preserving subsequence of
  `mirror`; lanes and ablations are compared with `mirror` (the engine), and
  `search` vs `mirror` measures the response layer. The previous exact-match
  check stopped every run on a corpus where the budget cut.

### Added — fair lane comparison for `search` (`mcp-server/eval/measure_lanes.py`, 1.0.645)

A comparison of `search` with a BM25-only and a vector-only lane over the June
label set measured the vector lane against labels biased away from it: the
judging pool held the hybrid and BM25 lanes only, and the label file keeps the
relevant ids alone, so a document only the vector lane returns had never been
judged and counted as non-relevant. A vector lane built on the `embed_text`
tool also embeds the query as a document (`passage: ` prefix with the Ollama
preset), not as `search` does (`embed_query`, `query: `).

The new script runs every configuration through `search`'s own pipeline
(`db_hybrid_search`: same query embedding, fusion, rerank and document
grouping; `search`'s defaults passed explicitly, and a `mirror` configuration
checked to return exactly `search`'s documents, else the run stops), varying
only weights and fusion options (BM25-only, vector-only, no rerank, keyword
preset, `rrf_k` 60). Every configuration's top-10 and the June relevant ids
form each query's pool, judged again by the June judge and prompt at
temperature 0 over the whole document text (cached in `judgments.jsonl`).
Per-query nDCG@5/@10 and Recall@5/@10, paired bootstrap 95% CIs, paired
sign-flip randomization tests with Holm correction, wins/ties/losses, per
bucket (fixed from the June labels: specific = at most 4 relevant). `--selftest`
checks the statistics offline; the whole run was checked against a real server
with a mock embedder and judge. Runs on the server host (`script_exec` is
loopback-only) with `ANTHROPIC_API_KEY`.

### Fixed — backup/restore and index caches: found by the backup property (0.3.446, mcp-server 1.0.644)

Found by the backup property (P10, `ironbase-backup/tests/pbt_backup.rs`):
random CRUD on file storage with checkpoints, compactions, reopens, file
copies and backups (full or incremental, single file or split, taken while
the database is open); every backup of the chain restored into an empty
directory and the latest over the database itself, a file copy put back by
hand; each must hold exactly the documents of its moment and answer the
B+ tree, fulltext, fuzzy and vector indexes the same way.

- **Two databases in one directory shared their vector caches.** The HNSW
  cache was `{index}.hnsw` (`c_vec_v.hnsw`), without the database name every
  other index file has: a second database with the same collection and
  vector field overwrote the first one's, whose vector search then returned
  the other database's vectors (none of its own documents). The cache is now
  `{db}_{index}_{hash}.hnsw` like the `.idx`/`.ftidx`/`.fzidx` files. An
  existing `{index}.hnsw` is renamed and used on first open only when no
  other database (a file with the `.mlite` magic) shares the directory;
  otherwise the vector index is rebuilt once from the documents.
- **A restore over a database left its vector caches in place** (restore
  removed `{db}_*.idx/.ftidx/.fzidx` only): the restored database searched
  the vectors of its later state, missing documents of the backup and
  returning deleted ones. Restore now removes every cache the core lists
  (`ironbase_core::index_cache_files`, also used for the old `.hnsw` names),
  and fails if one cannot be removed.
- **Caches of a later state were loaded** when a database file was put back
  by hand (a file copy, a filesystem snapshot) next to the caches the
  database had written since: B+ tree, fulltext, fuzzy and vector indexes
  answered from the later state. A cache stamped with a transaction the
  database never committed (`last_flushed_tx_id` above the highest
  committed transaction at open) is now rebuilt instead of loaded.
  Limit: caches written by a *different* history with a lower transaction
  stamp (putting back copy A, using it, then putting back an older copy B)
  cannot be told apart; delete the caches (`index_cache_files`) or use the
  backup tool, which does.
- **Fulltext: updating a document twice after a reopen left its previous
  words searchable.** An index loaded from its file has no open handle, so a
  document written after the load keeps its tokens in memory with offset 0
  (the documented "in memory" mark); `remove` decided by the storage path
  alone and read the record at the start of the file instead, so the second
  update did not retract the first one's words (and a standalone index
  failed with `Corrupt .ftidx`). `remove` and the BM25 length rebuild now
  read a document's tokens where its offset says. The P9 on-disk property
  now rewrites documents (some more than once) after the reload, and fails
  without the fix.
- **An incremental backup after a split backup failed** (`incomplete frame`
  / `Data corruption detected`): the previous backup's database header was
  decoded from its first part alone, and a zstd block can span parts. It is
  now read through all parts (the reader restore uses).
- **Two full backups in the same second:** the chain starts at the newest
  full backup by whole-second timestamp; with a tie (or a clock that went
  back) it could keep the older one, so the newest backup was not found by
  name and a restore of the latest one silently restored the older chain.
  Every backup's timestamp is now later than every existing backup of the
  database in the directory.
- **Compaction detection of incremental backups was unreliable**: it
  compared `last_compact_size`, which reached the on-disk header only at the
  next checkpoint (a backup right after a compaction stored the old value;
  every later incremental was refused), is seeded from the file size on open,
  and can repeat when two compactions produce the same size (an incremental
  would then be stitched onto another layout). **New header field
  `compaction_count` (header version 7)**, incremented by every compaction
  and written in the header of the compacted file itself; incremental backups
  compare it (older headers keep the old check; a mix means a compaction
  happened). A refused incremental after a compaction now reports
  `LayoutChanged` rather than `DatabaseShrunk`.

### Fixed — property tests overflowed the test thread's stack (Windows CI)

`pbt_crash_recovery` died with `STATUS_STACK_OVERFLOW` on the Windows debug
build: the shared generators (`arb_scalar`, `arb_field_value`, `arb_doc`,
`arb_query`, `arb_update`) nested their strategy types inline, so each
`new_tree` frame of a generated step held the whole value-tree type (about
28 KB per frame in a debug build, over 1.5 MB for one step on Linux, more on
Windows, against the 2 MB test-thread stack; random inputs decided whether a
run crossed it). They are boxed now, as `arb_crud_op` already was: every
property runs within 768 KB.

### Added — P10 backup property

`ironbase-backup/tests/pbt_backup.rs` (see above; `proptest` dev-dependency
of the backup crate, already in the workspace), in the nightly run. Regression
tests: `index_persistence_tests.rs` (vector caches per database, legacy cache
claim, caches of a later state, compaction count), `audit_tests.rs` (same
second full backups, incremental after a split backup and after a backup of
a freshly compacted file, restore removes every cache).

### Fixed — fulltext: a tokenless text did not replace an indexed one (0.3.445)

`FulltextIndex::insert` on an indexed id replaces it (an idempotent re-insert,
e.g. on replay), but a new text without tokens (empty, only stop words)
returned before the old postings were removed: the old document stayed
searchable and counted. The replacement now happens first. (Sourcery review
on #236; the P9 add/remove property now also replaces with `insert` and with
tokenless text, and fails without the fix.)

### Added — P9 search properties and a nightly property/fuzz run (0.3.445)

- **P9** (`ironbase-core/tests/pbt_search.rs`), fulltext: the top-k equals a
  raw BM25 oracle (Hungarian, English, no language); removing documents
  answers as never having indexed them and an update as the new text alone;
  flushed, reloaded lazily (posting cache) and changed again, the index still
  answers as the oracle; a document is found by each word it keeps, asked in
  upper case or with decomposed (NFD) accents. HNSW: recall@k against
  brute-force cosine at least 0.9; removed vectors never returned (before and
  after an orphan rebuild); results distinct, ordered, as many as the live
  vectors allow. No fault found. A text without tokens (empty, only stop
  words) is not indexed and counts neither in N nor in the average length.
- **Nightly CI** (`.github/workflows/nightly.yml`, 02:17 UTC and on demand,
  numeric `cases` input): every property with `PROPTEST_CASES=2000` (P1–P9,
  the earlier `property_tests`, `property_index_query_planner_tests` and
  transaction properties, which now honour `PROPTEST_CASES`; core, MCP
  server, bridge), new `.proptest-regressions` files uploaded on failure, and
  each fuzz target for 60 s with its crash artifacts uploaded. Read-only
  token, no credentials persisted by checkout.

### Security — MCP authorization and request handling (1.0.642, ironbase-bridge 0.3.444)

Found by the MCP properties (P8): every shipped tool × caller × argument
shape against the authorization spec, and random JSON-RPC requests into the
stdio and HTTP handlers and the bridge.

- **Write tools without a collection argument passed the ACL vacuously:**
  the check ran over an empty list of collections, so a read-only external
  caller could `transaction_begin`, commit or roll back transactions by id,
  and `embed_job_cancel` jobs. A call that names no collection is now checked
  against the catch-all `*` rule.
- **Built-in `_system.*` rules could be overridden:** an exact ACL for a
  `_system` collection (which `acl_set` accepts, e.g. `_system.api_keys`)
  took precedence over the built-in localhost-only rule. Built-in rules are
  now checked first.
- **`prefix.*` ACL patterns matched without the dot:** `team.*` covered
  `teammates`. It now covers `team.<name>` only.
- **Request cancellation across clients (HTTP):** in-flight requests were
  tracked by JSON-RPC id alone, so a client could cancel another client's
  request by guessing its (often sequential) id, and two clients using the
  same id replaced each other's cancellation flag. Requests are now tracked
  per client (API key or IP).
- **Requests left unanswered:** a notification-only method
  (`initialized`, `notifications/*`) sent with an id got no response from
  either transport; the bridge forwarded a `"id": null` request as a
  notification (serde read `null` as a missing id) and answered nothing when
  the server sent a 204 or an empty body to a request. Each now gets a
  JSON-RPC error with its id.

### Fixed — B+ tree (0.3.444)

Found by the B+ tree property (P6, `tests/pbt_btree.rs`): random insert/delete
sequences with repeated and mixed keys against a sorted multiset.

- **Descending scan with `limit: Some(0)`** returned one document (the
  ascending scan none): the limit was checked after collecting.
- **`-0.0` and `0.0`:** `OrderedFloat` compared bits for equality but values
  for order, so the two were "different" keys ordered Equal (Rust's
  `Ord`/`Eq` contract broken; a unique index rejected one next to the other by
  its order while equality kept both). They are now one key: equal, one hash.

### Added — P6, P7 and P8 properties

- **P6** `tests/pbt_btree.rs`: size, point search, count and scan (bounds
  inclusive or not, skip, limit, both orders) and the full scan agree with
  the model; a unique tree rejects exactly the repeated keys; `IndexKey`'s
  order is total and consistent with its equality.
- **P7** `tests/pbt_aggregation.rs`: `$match` equals `find`; `$group` (by a
  scalar field, and by a field holding arrays) with `$sum`/count/`$avg`/
  `$min`/`$max` equals the oracle; `$count`; `$unwind` row count;
  `$sort`+`$limit` (top-K) and `$sort`/`$skip`/`$limit` equal a full sort's
  slice; with and without indexes. No fault found.
- **P8** (mcp-server, ironbase-bridge; no new dependency, a seeded
  generator): every tool denies what the caller may not do; any request to
  the stdio and HTTP handlers gets one answer with its id (a notification
  none); the bridge answers every request with its id for any server reply.

### Fixed — crash recovery: lost index entries, double-counted deletes, a compound index rebuilt wrong (0.3.443)

Found by the crash recovery property (P3, `ironbase-core/tests/pbt_crash_recovery.rs`).
Each fix has a focused test in `tests/chaos_crash_tests.rs` that fails without it.

- **Transaction ids reused after a checkpoint and a crash (most severe):**
  index files are stamped with the highest transaction id they contain, but
  the header's tx-id watermark was persisted only by a clean close. After a
  checkpoint (every 60 s in the MCP server) and a crash, the next session
  restarted its transaction ids below the index files' watermark, and the
  WAL replay after a second crash skipped those transactions as already
  indexed. Their documents were missing from the `_id` index: update and
  delete by `_id` matched nothing, and a duplicate `_id` could get in. The
  WAL now tracks the highest transaction id it logged, and the storage
  writes it into the header in the metadata write that precedes every WAL
  clear.
- **A committed WAL transaction behind a "clean" header:** `open` clears the
  clean-shutdown flag only in memory; it reaches the file at the first
  metadata flush, after the first WAL commit. A crash in between read as a
  clean shutdown, so the replayed operations never reached the index files.
  Recovered committed transactions now mark the session as not clean.
- **`_id` index without a file:** an `_id` index created empty (no `.idx`, e.g.
  a crash before its first flush) over a non-empty catalog was trusted by the
  fast path and never rebuilt; the next checkpoint persisted it empty.
- **Stale index after a failed replay:** an index file written by
  `create_index` (watermark 0) fails the WAL replay guardrail after a crash,
  but the rebuild only covered empty indexes, so the loaded index kept missing
  every document inserted after it. Failed-replay B+ trees are now rebuilt
  from the documents, as the fuzzy/fulltext/vector indexes already were.
- **Compound and case-insensitive indexes rebuilt as single-field ones:** the
  empty index created for a rebuild after a crash took one field and no case
  folding; a unique compound index on (a, b) came back unique on `a` alone and
  rejected valid inserts. It is now built from the whole definition.
- **Replayed deletes counted twice:** a runtime delete keeps the id in the
  catalog, pointing at its tombstone. Replaying a delete (or an insert) over
  metadata that already held it took that entry for a live document, and the
  live count went wrong (`count_documents` returned 0 for 1 document). Replay
  now reads whether the entry is a tombstone.
- **WAL cleared under dirty metadata:** `checkpoint_wal_clear_only` now writes
  dirty metadata before dropping the WAL, so the invariant holds on every
  checkpoint path.

### Fixed — a corrupted HNSW cache file made every search loop (0.3.443)

Found by the roundtrip property (P5): a damaged `max_level` (e.g. 2^57) loaded
fine, and every search then descended from that level for good. Loading now
rejects a `max_level` above every node's level, and the index is rebuilt from
the documents.

### Added — P3 crash recovery and P5 roundtrip properties (0.3.443)

- **P3** (`tests/pbt_crash_recovery.rs`): the P2 CRUD state machine on file
  storage with crashes mixed in (the files as the running process left them,
  reopened), plus a transaction cut anywhere before its WAL commit (must leave
  no trace) and one committed to the WAL but not to the data file (must be
  applied entirely, indexes included). Every P2 invariant is checked after
  every step. The P2 machine moved to `tests/pbt_support/crud.rs` and gained
  a compound index operation.
- **P5** (`src/pbt_roundtrip_tests.rs`): stored documents (any JSON, reopened),
  WAL entries, B+ tree index files (eager and lazy load), HNSW index bytes and
  V4 fulltext posting lists read back exactly; each has a damaged-bytes pair
  (a damaged WAL entry is always rejected; the others never panic or hang).

### Changed — update operators follow MongoDB where they lost data or miscounted (0.3.442)

Found by the update operator property (P4, `ironbase-core/tests/pbt_update_operators.rs`):
random documents and updates against an oracle of the MongoDB semantics,
20 000 cases classified before the fixes.

- **A path through a scalar overwrote it:** `{"o": 5}` + `$set {"o.x": 1}`
  stored `{"o": {"x": 1}}` and lost the 5 (also `$inc`, `$push`,
  `$addToSet`). The update is now rejected (`InvalidQuery`), as in MongoDB.
- **`$inc` stored what it could not:** a float result that is not finite
  (`1e308 + 1e308`) was stored as `null`; `$inc` on a non-number was
  silently ignored; an int64 overflow saturated at `i64::MAX`/`MIN`. All three
  are now rejected and nothing is written.
- **Modified count and no-op writes:** an update that leaves the document as
  it was (`$set` to the current value, `$unset` of a missing field, `$push`
  of an empty `$each`, ...) reported `modified = 1` and wrote a new version
  (tombstone, document, index update). It now reports 0 and writes nothing
  (MongoDB `nModified`). A type change (`1` → `1.0`) is still a modification.
- **`$addToSet`:** numbers compare by value as in `$pull` and queries (`2` is
  already in `[2.0]`); `$each: []` on a missing field creates `[]`.
- **Upsert used its own copy of every operator**, drifted from the update
  path (`$inc` to infinity stored 0, `$inc` on a string overwrote it, `$push`
  on a scalar and unknown operators were ignored). `create_upsert_document`
  and `upsert::apply_update_to_base` now apply the shared operators and
  return `Result<Value>`; an upsert may still set the new document's `_id`.
- **MCP `update_one`/`update_many`:** the auto-embed refresh after an update
  is gated on matched documents (the source-hash check decides), so an update
  that changes nothing still backfills a vector stored without a hash.
- **`live_document_count` migration (follow-up to 0.3.441):** decided by the
  field missing from the stored metadata instead of reading the catalog's
  records at open; a stored 0 is kept.

### Added — P4 update operator properties (0.3.442)

- `update_one` against the oracle: rejected exactly when MongoDB rejects;
  otherwise the stored document and the modified count are the oracle's.
- `update_many` over an indexed collection: documents and index answers
  agree with the oracle afterwards; a rejected `update_many` writes nothing.
- P2 (CRUD state machine) now checks modified counts exactly.

### Added — property-based tests: query paths and a CRUD state machine (0.3.441)

Phase 1 of the property-based testing plan (`ironbase-core/tests/pbt_*`,
shared generators and reference oracle in `tests/pbt_support/`).

- **P1 query differential** (`pbt_query_differential.rs`): random documents
  (integers, floats that need 17 digits, a subnormal, `-0.0`, accented
  strings, booleans, nulls, arrays, a nested object, missing fields) and
  random queries (`$eq/$ne/$gt/$gte/$lt/$lte/$in/$nin/$exists/$not`, ranges,
  `$and/$or/$nor`). `find`, `count_documents`, `find_one`, `find_streaming`
  and `aggregate([$match])` must answer what the oracle answers: without an
  index, indexed before and after the inserts, with a compound index, in
  memory and on file storage before and after reopening.
- **P2 CRUD state machine** (`pbt_crud_state_machine.rs`): random sequences of
  inserts, updates and deletes (by `_id` and by filter, `$set/$unset/$inc`),
  index creation and removal, and on file storage checkpoint, compact and
  reopen, against a `BTreeMap` model. After every step: `find({})` equals the
  model, count and live document count equal its size, `document_order` is
  exactly the catalog's ids, matched counts equal the oracle's, and probe
  queries agree with it.
- Case counts are sized for PR CI; `PROPTEST_CASES` raises them. Failing
  cases found so far are kept in the `.proptest-regressions` files.

### Fixed — three faults found by the properties (0.3.441)

Each has a focused regression test that fails without the fix.

- **Empty collection scan read a metadata block:** on file storage, a full
  scan (`aggregate`, `find_streaming`) of a collection with no documents
  covered the region before the latest metadata, which also holds earlier
  metadata blocks and other collections' documents, and failed with
  `Corruption("Failed to parse document at offset 256")`. An empty catalog
  now scans nothing (`collection_core/cursor.rs`).
- **Deleted documents came back in the count after reopening:** a delete
  keeps the id in the catalog, pointing at its tombstone. When every document
  of a collection was deleted, the live count was 0 with a non-empty catalog,
  which the load-time migration for databases from before the live count
  took for the old format: it set the count to the catalog size, so
  `count_documents({})` returned the deleted documents' number for an empty
  collection. The migration now applies only when the catalog holds a live
  document (`storage/metadata.rs`).
- **Panic on an empty indexed range:** a range whose lower bound is above its
  upper bound (`{"v": {"$gt": 9007199254740992, "$lt": 0}}`) made the
  validated index count slice a leaf with start past end and panic
  (file storage, `count_documents`/`find`). It now counts 0
  (`index/btree.rs`).

### Fixed — ironbase-bridge: hung requests, shutdown, oversized bodies, admin key scope (ironbase-bridge 0.3.440)

Bridge review 2026-10-27; each fault reproduced against a mock server.

- **No timeout, no shutdown in flight:** the HTTP client had no time limit,
  and SIGINT/SIGTERM were only watched while reading stdin. A server that
  never answered held the bridge forever: two SIGTERMs were ignored for
  220 s, only SIGKILL stopped it. Now: 10 s connect timeout, a request
  timeout (`--timeout-secs` / `MCP_TIMEOUT_SECS`, default 3600, 0 = none;
  the server builds indexes without a limit), and the shutdown signal also
  ends a request in flight (exits at once).
- **Panic on a non-ASCII error body:** an HTTP error body over 10 MB was
  cut at byte 1000 (`&t[..1000]`), which panicked inside a multi-byte
  character (`'é'`, exit 101). It is now cut at a character boundary.
- **Size limit read the whole body first:** without `Content-Length`
  (chunked, behind a proxy) `response.text()` read the entire body before
  checking the 10 MB limit. Bodies are now read in chunks and dropped past
  the limit.
- **Admin key in every tool call:** `--admin-key` was injected into every
  `tools/call`, handing every tool call (and so a prompt-injected agent) the
  admin key. It now goes only into `admin_*` tools, the only ones that take
  it; an explicit `admin_key` argument still wins.
- **JSON-RPC conformance:** error responses without a known id carry
  `"id": null` (the field was omitted); a request without `params` is
  forwarded without them (it was forwarded as `"params": null`).
- **Tests:** the crate had none; 6 tests against a local mock server cover
  each fix (run by the workspace `cargo test` in CI).

### Fixed — A corrupted HNSW cache file fails its load instead of panicking the first search (ironbase-core 0.3.439)

Found reviewing the panicking paths (`unwrap` / `expect` / indexing) of the
production code (2026-10-26).

- **Review:** clippy `unwrap_used` / `expect_used` / `panic` on the
  non-test code: ironbase-core 31 `unwrap`, 6 `expect`, 2 `panic!`; all are
  guarded by a check right before them (`len() == 1`, `contains_key`,
  non-empty batch) or test-only; mcp-server, the bindings and backup add a
  dozen more, all guarded. The ~3000 of a plain grep counted test modules.
  The risk lay in indexing on bytes read from disk: every index file, the
  database file and the WAL were corrupted 510 ways each (truncation, bit
  flips, overwritten lengths) and loaded and used under `catch_unwind`.
  B+ tree, fulltext, fuzzy, `.mlite` and WAL: no panic (a corrupted WAL
  middle refuses to open with `WAL corruption detected`; a truncated one
  recovers). **HNSW: 54 of 510 panicked.**
- **Root cause:** `HnswIndex::from_bytes` / `from_reader` accepted any graph
  bincode could decode: a neighbour or entry index past the node list, or a
  vector of another dimension, panicked the first search (`nodes[idx]`, the
  SIMD dimension assert).
- **Fix:** the three deserialization paths end in `finish_load`, which
  checks the entry point, every neighbour index, each node's layer count
  and dimension and the id map before setting the norms; a broken graph
  fails the load, and both callers rebuild the index from the documents.
- **Tests:** `corrupted_graph_fails_the_load` (each invariant, both
  loaders), `corrupted_cache_bytes_never_panic` (340 mutated cache files);
  both fail without the check.

### Security — ironbase-backup: zstd 0.14 (zstd-safe 8.2.0)

- RUSTSEC-2026-0396 / -0399 / -0400 (zstd-safe < 8.2.0: out-of-bounds seek
  table read, use-after-free through dictionaries and one-shot decompression)
  failed `cargo audit`. `ironbase-backup`, the only user, now depends on
  `zstd = "0.14"` (zstd-safe 8.2.0). No code change; the zstd frame format is
  unchanged, so existing backups restore as before (backup tests pass).

### Changed — Write paths convert a document for validation only when there is something to check (ironbase-core 0.3.438)

Speed review 2026-10-26, Value ⇄ Document ⇄ JSON round trips (step A).

- **Root cause:** every write converted the document to a JSON value
  (`serde_json::to_value`, ~3 µs) separately for the schema check
  (`validate_document`, also without a schema), the unique-index check
  (`check_index_constraints`, also without a unique index) and, in
  `insert_many` / `update_many`, the in-batch duplicate check;
  `update_many` then built the stored form again by printing and parsing
  `document.to_json()`.
- **Fix:**
  - `validate_document` returns at once without a schema;
    `check_index_constraints` returns at once without a unique index other
    than `_id` (`IndexManager::has_unique_index_except`). Every write path
    benefits.
  - `insert_many` (both prepare paths) and `update_many_prepare` convert the
    document once and pass the value to the schema, the batch and the
    unique checks (`check_index_constraints_value`). `update_many` keeps
    that value as the stored form: equal to the parsed `to_json()` it
    replaces, now that floats parse exactly (0.3.437;
    `update_many_new_value_matches_stored_json`).
  - The checks run in the same order as before.
- **Effect** (A/B, best of 3, benchmark documents, MemoryStorage):
  `insert_many` of 20K 263–266 ms → 165–204 ms; `update_many` of 10K
  471–498 ms → 377–411 ms.
- **Test:** `validation_converts_only_when_there_is_something_to_check`
  counts the conversions (`VALIDATION_DOC_CONVERSIONS`, test builds: 0
  without a schema and a unique index across insert_one / insert_many /
  update_many / update_one) and checks that a schema violation and a
  duplicate are still rejected by every path.

### Fixed — Stored floats read back bit for bit: equality queries found ~11% of them not (ironbase-core 0.3.437)

Found while checking the update_many value round trip (2026-10-26).

- **Symptom:** an equality query on a float field missed ~11% of random
  float values (222 of 2000 in a test), by a collection scan and by an
  index alike; a document read back could hold a neighbouring float
  instead of the written one.
- **Root cause:** documents are stored as JSON with the shortest exact
  representation, but `serde_json` without its `float_roundtrip` feature
  parses floats with a fast algorithm that can be off by 1 ULP. ~9% of
  random floats did not survive print → parse.
- **Fix:** the workspace `serde_json` dependency enables `float_roundtrip`
  (every crate inherits it). Parsing 100K benchmark documents took the same
  time with and without it (207 ms vs 223 ms, within noise).
- **Existing data:** stored bytes were always the exact value, so documents
  written before read back exactly from now on. Values that an update or a
  rewrite read and wrote again under the old parser may have been stored
  1 ULP off; those stay as stored.
- **Existing B+ tree indexes:** an `.idx` file built from documents read
  under the old parser can hold float keys 1 ULP off the stored values, so
  an index equality lookup would miss a document a scan now finds. The
  footer now carries `BTF2` (exact float keys; same 12-byte layout as
  `BTFT`, whose watermark it keeps). A file with the `BTFT` footer or none
  is not loaded but rebuilt from the documents once at the first open,
  marked dirty and written back with `BTF2` (`_id` indexes excepted: their
  keys are never floats). One-time cost: a catalog rebuild of each such
  index (~0.7 s per 100K documents per index).
  `test_index_files_from_before_exact_floats_are_rebuilt_once`.
- **Test:** `test_floats_read_back_exactly_and_are_found_by_equality`
  (file storage: equality by scan and by index, bit-exact read after
  reopening). It fails without the feature.

### Fixed — update_many converts each document once for all B+ tree indexes (ironbase-core 0.3.436)

Speed review 2026-10-26, update_many breakdown.

- **Root cause:** `batch_update_indexes` converted the old and the new
  document to a JSON value (`serde_json::to_value`, ~3 µs each) inside the
  per-index loop, and once more per compound index for its array check:
  2 × (indexes) + compound conversions per update. With the benchmark's 4
  indexes, 10K updates made ~90K conversions; the index pass took ~290 ms.
- **Fix:** both values are converted once per update before the index loop
  and shared by every B+ tree index and the compound preflight (only when
  the collection has a non-`_id` B+ tree index). Behaviour is unchanged,
  including the logged skip of a document that fails to convert and the
  preflight's error.
- **Effect:** the index pass of 10K updates with 4 indexes ~290 ms →
  ~90 ms (A/B, best of 3). `speed_benchmark_full_suite` (A/B, 3 runs
  each): `update_many` of 10K 1.15–1.25 s → 1.04–1.15 s, of 20K
  (`$inc`) 1.79–2.06 s → 1.50–1.86 s. (The benchmark's absolute times
  vary ~1.5x between runs on the same build; the earlier ~2.7 s / 1.23 s
  figures are within that noise.) `perf_update_many_converts_once_for_all_indexes`
  counts the conversions (`INDEX_DOC_CONVERSIONS`, test builds): 2 per
  update with 8 indexes, 16 before.
- **Breakdown of what remains** (10K updates, benchmark, ~70 µs each,
  spread evenly): id lookup 5, read 4, `Document` conversion 4, batch
  validator 3, constraint/schema checks 7, stored-form serialization 5,
  persist conversions 8, indexes 9, storage write 11 µs. No single step
  dominates; the remaining cost is the repeated Value ⇄ Document ⇄ JSON
  round trips per document.

### Fixed — update_many / delete_many write in batches, one document_order pass per batch (ironbase-core 0.3.435)

Speed review 2026-10-26, update_many / delete_many.

- **Root cause:** an update or a runtime delete rewrites a known id (the
  new version, or its catalogued tombstone), and every rewrite removed the
  id from `document_order` with a scan of the whole order: O(matched × n).
  `update_many` of 10K documents among 100K took ~1.7 s, `delete_many`
  ~1.7 s, ~90% of it in that scan.
- **Fix:** `RawStorage::write_documents_raw` writes several documents of one
  collection and updates `document_order` once for the batch
  (`CollectionMeta::append_to_document_order`, one pass for all rewrites,
  also after a failed write). `update_many` writes its documents in chunks
  of 1024; `delete_many` tombstones each chunk under one storage write lock
  through `tombstone_docs_atomic` (same re-read + re-match per document;
  `tombstone_doc_atomic` is its one-id case). A repeated id in a chunk is
  tombstoned once. The resulting order is the same as before.
- **Effect:** 10K of 100K documents: `update_many` ~1.7 s → ~0.17 s,
  `delete_many` ~1.7 s → ~0.15 s. 1000 documents among 100K cost ~1.6x
  those among none instead of ~10x
  (`perf_update_and_delete_many_in_large_collection`). In
  `speed_benchmark_full_suite` (10K of 100K documents, unindexed filter):
  `update_many` 2.15 s → 1.23 s, `delete_many` 2.29 s → 0.44 s; the rest of
  `update_many` is outside the order maintenance.
- **Lock hold:** `delete_many` now holds the storage write lock per chunk
  (~30 ms for 1024 documents) instead of per document.

### Fixed — Inserting a document no longer scans the collection's write order (ironbase-core 0.3.434)

Speed review 2026-10-26, insert_many.

- **Root cause:** every document write ran
  `document_order.retain(|id| id != doc_id)` before appending the id, a
  scan of every id in the collection, even for a new id that cannot be in
  it. Inserting n documents was O(n²): batches of 1000 into MemoryStorage
  went from ~5 ms (empty) to ~90 ms (100K documents).
- **Fix:** `document_order` holds exactly the catalog's ids (restored on
  load, after compaction and catalog rebuild), so only a rewrite of a known
  id is removed first; a new id is appended. Applied to both
  `MemoryStorage` writes and `StorageEngine::write_document` /
  `write_document_full`. `rebuild_catalog_from_file` no longer maintains
  the order per record: it sorts the rebuilt catalog by offset once
  (`CollectionMeta::rebuild_document_order`, shared with the load-time
  migration), O(n log n) also for a file full of rewrites.
  WAL metadata recovery keeps the scan: its base snapshot may predate
  `document_order`.
- **Effect:** 1000 inserts into 100K documents cost ~2x an empty
  collection instead of ~250x (`perf_insert_into_large_collection`), and
  100 batches of 1000 take ~4.6 ms each instead of up to ~90 ms.
- A rewrite (update) still scans the order once; for `update_many` /
  `delete_many` see 0.3.435.

### Changed — Converting a document for query matching moves its fields (ironbase-core 0.3.433)

Speed review 2026-10-25, E.

- **Root cause:** every document a query checks goes through
  `Document::from_value_owned`. That function used the derived
  `Deserialize`, whose `#[serde(flatten)]` field buffers every value
  through serde's intermediate representation: two deep copies per
  document. Per 20K documents this took ~70 ms, against ~38 ms for parsing
  the JSON and ~2.5 ms for `matches` itself.
- **Fix:** an object with an `_id` moves its entries into `fields` and
  deserializes only the id. Anything else (not an object, or no `_id`)
  still takes the derived path and fails exactly as before.
- **Equivalence:** `from_value_owned_matches_derived_path` compares the two
  paths on integer, string, hex-string and edge-case ids, nested values,
  unicode and empty keys, and every invalid input. They give the same
  document or both fail.
- **Measured** (100K documents, release): collection scans take
  0.34–0.46 s instead of ~0.6–0.8 s; indexed range and nested finds
  (10K results) ~82 ms instead of ~120 ms; the equality find (20K results)
  ~160 ms instead of ~200–290 ms; `delete_one` ~0.3 s instead of ~0.6 s.
- **Guard:** `perf_document_from_value_skips_flatten` checks that the
  conversion is at least 2.5x faster than the derived path, with the
  input clone timed and subtracted from both sides. Measured 3.7–4.5x.

### Fixed — Index-based `$group`, distinct and sort no longer turn off after a delete (ironbase-core 0.3.432)

Speed review 2026-10-25, F.

- **Root cause:** `index_covers_every_doc` and `index_keys_single_type`
  decide whether an index can stand in for a scan. They compared the
  index's validated entry count with `document_catalog.len()`. A runtime
  delete writes the tombstone through `write_document_raw`, in both file
  and memory storage, so it keeps the document's id in the catalog,
  pointing at the tombstone. Only a reload, compaction or WAL replay
  (`write_tombstone_full`) drops it. Verified on a file-backed database:
  100 documents, one delete → catalog 100, live 99. So after a single delete the counts never
  matched, and every empty-filter `$group` count, `distinct` and
  index-ordered sort fell back to a full scan. In the benchmark the
  `$group` count went from ~20 ms to ~1 s.
- **Fix:** both checks compare against `live_document_count`, which a
  delete decrements. The catalog is still used to validate each entry.
  Without deletes nothing changes, because the catalog size equals the
  live count.
- The old check also accepted the wrong case after deletes: it matched
  only when the index still held entries for every tombstoned document,
  that is, exactly when an index count would include deleted documents.
- **Guard:** `perf_index_paths_survive_a_delete`. After deletes:
  - the index still covers every document;
  - the `$group` count and `distinct` leave the deleted documents out
    and read no documents;
  - an empty-filter sort served by the index skips them in order and
    reads only its page.

  The test-only `DOC_READS` counter now also counts the streaming cursor's
  scan, which is how the guard tells the index path from a scan. The old
  code fails the test: `$group` reads 999 documents.

### Fixed — Speed benchmark measures the indexed path, not the query cache (ironbase-core 0.3.431)

Speed review 2026-10-25, D.

- **Root cause:** `speed_benchmark_full_suite` ran each query twice: once
  as a collection scan, then again after creating an index. The scan
  cached the result: the query cache holds up to
  `QUERY_CACHE_MAX_RESULT_IDS = 10_000` ids, and an index build changes no
  data, so nothing invalidated it. The "indexed" `score` and
  `profile.level` timings (10,000 results each, 0.1 ms to collect ids,
  "7.9x / 17x faster") therefore measured a cache hit. Only `category`
  (20,000 results, too many to cache) measured the index.
- **Fix:** before the indexed queries the benchmark sets a field on one
  document and unsets it again, which invalidates the cache. It does not
  insert and delete a document, because a deleted document turns off the
  index-based `$group` count measured later (18 ms → 1 s; a separate item).
- **Measured** (100K documents, release build): the indexed range and
  nested queries take ~120 ms for 10K results (~6x a scan). The equality
  query takes ~200–290 ms for 20K results (~2–4x).
- **CLAUDE.md:** the MemoryStorage speed table now lists measured values
  (~14K inserts/s, ~120 ms per 10K indexed results, ~0.3 s per `$group`
  over 100K documents). The old figures (~200K inserts/s, ~500K indexed
  finds/s) did not reproduce.

### Changed — An indexed find reads each document once (ironbase-core 0.3.430)

Speed review 2026-10-25, C.

- **Root cause:** an index plan's candidates are verified against the
  query. `collect_doc_ids_from_plan` reads and parses every candidate,
  keeps only its id, and `find` / `find_with_options` then read and parse
  each matching document a second time.
- **Fix:** the verification keeps the matched documents in result order
  (`VerifiedDocs`, through `collect_doc_ids_from_plan_into` /
  `collect_doc_ids_with_options_into`). The find uses them instead of
  reading again.
  - Memory guarantees are unchanged. The documents are kept only when the
    find would hold them anyway: no sort (the top-k heap and the implicit
    cap stream), and either no projection or a response cap.
  - With a response cap set, the kept documents are bounded by it. Past
    it they are dropped and the find reads by id as before, reporting the
    cap exactly as before. Without a cap (`find`, uncapped
    `find_with_options` without projection) they are the result the find
    returns anyway.
  - A cached or non-index result keeps nothing and reads once, as before.
  - Scope: the single index plan of `find` / `find_with_options`. The
    per-clause fallback of `$and` / `$or` and `find_with_hint` still read
    twice.
- **Measured:** the equality find on `category` (20K of 100K documents)
  went from 257 ms to 228 ms. The gain is small because the verification
  is dominated by converting each document for matching:
  `Document::from_value_owned`, the serde `flatten` path, takes ~70 ms per
  20K documents, against ~38 ms for parsing and ~2.5 ms for `matches`.
  That conversion is a separate item.
- **Guard:** `perf_indexed_find_reads_each_document_once` is a
  deterministic count of document reads, via a test-only `DOC_READS`
  counter. `find` and `find_with_options` on 1000 indexed matches each
  make 1000 reads; the old code made 2000 and fails the test. The guard
  also checks that indexed results agree with a scan, and that the
  response cap error still fires.

### Fixed — B+ tree insert/delete quadratic on low-cardinality fields (ironbase-core 0.3.429)

Speed review 2026-10-25, A.

- **Root cause:** within one key, entries were in insertion order. So
  `delete_from_node` scanned every entry with the key, across every leaf
  the key spans. That made it O(D) for a key shared by D documents. The
  index build (`build_insert`) runs that delete before every insert to
  stay idempotent, so building an index on a field with few values was
  O(D²). `create_index` on 5 values over 100K documents took 26 s; on a
  unique field it took 0.9 s. Every delete and update on such an index
  paid O(D) too.
- **Fix:** entries are kept in (key, doc_id) order.
  - A leaf finds an entry by binary search (`leaf_pair_position`).
  - An internal node picks the child by binary search over its children's
    first entries (`child_for_pair`); empty children left by deletes are
    skipped.
  - Insert and delete are now O(log² n) however many documents share a
    key.
- **Older index files:** files written before 0.3.429 may hold equal keys
  in insertion order. On a full load (eager, or lazy then
  `ensure_fully_loaded`) one O(n) pass checks the order, and an unordered
  tree is rebuilt once in memory (`ensure_pair_order`). The file format
  is unchanged; the next write of the index stores the ordered tree.
- **Measured** (benchmark suite, 100K documents):

  | Operation | Before | After |
  |---|---|---|
  | `create_index(category)` (5 values) | 26 s | 0.75 s |
  | `create_index(profile.level)` (10 values) | 5 s | 0.77 s |
  | `(category, score)` compound index | 5.3 s | 1.5 s |
  | `delete_many` of 10K documents | 5.8 s | 2.6 s |

- **Guard:** `perf_btree_build_low_cardinality` checks that a build on 5
  keys is at most 3x a build on unique keys. Measured ~1.3x; the old code
  measured 308x and fails the test.

### Fixed — B+ tree insert copied nodes on every insert (ironbase-core 0.3.428)

Speed review 2026-10-25, B.

- **Root cause:** the split check (`insert_into_node`) estimated a node's
  size from a clone wrapped in `BTreeNode`. That cloned the leaf (up to
  128 keys and ids) on every insert. Worse, `InternalNode.children` holds
  the child `Box`es, so on every child split it deep-copied the internal
  node's whole subtree. At root level that copied the entire tree each
  time a leaf split.
- **Fix:** `estimate_leaf_size(&LeafNode)` and
  `estimate_internal_size(&InternalNode)` work on references. The estimate
  itself is unchanged.
- **Measured:** 100K String-key inserts take 1.22 s before and 0.135 s
  after (9x); 400K inserts take 7.7 s before and 0.92 s after. Every
  index write path benefits: `create_index`, inserts and updates.
- **Guard:** `perf_btree_insert_vs_btreemap` checks that inserting 100K
  entries into the B+ tree is at most 6x slower than std `BTreeMap`.
  Measured ~2.3x now; the old code measured 22.9x and fails the test.

### Added — Performance regression tests in CI (ironbase-core 0.3.427)

- **New CI job `Performance regression`** (ubuntu, `--release`):
  `cargo test --release -p ironbase-core --lib perf_ -- --test-threads=1`.
- **No absolute timings.** On shared runners those are noise. The tests
  check two kinds of measurement instead:
  - **Work counts (deterministic, debug and release):**
    `perf_hnsw_distance_evaluations` counts HNSW distance evaluations
    through a test-only thread-local counter in `distance_to`. It runs 1000
    inserts and 200 top-10 searches of 16-dimensional vectors with Cosine
    and Euclidean. Measured: ~5.8K evaluations per insert and ~590 per
    search. Bounds: 7,300 and 740.
  - **Speed ratios (release only):** fast path vs a plain reference in
    the same process, best of 15 rounds:
    - T6 SIMD distance kernels vs a serial sum, ≥1.5x (measured 3.5–4x);
    - T2 `parse_document_skipping` vs a full parse, ≥1.6x (measured
      ~2.4x);
    - D2 V4 posting-list decode vs V3 JSON, ≥2x (measured ~4x).
- When an intended change moves a measurement, update its bound in the
  same change.

### Changed — Fulltext index file format V4: binary posting lists (ironbase-core 0.3.426)

Hybrid search review 2026-10-17, D2 (approved by the owner).

- **Format:** `.ftidx` V4 keeps the V3 layout; each token's posting list is
  binary instead of JSON — a varint entry count, then per entry a tag byte
  (Int / String / ObjectId), the id (Int ids as zigzag varint deltas) and the
  term frequency as varint. Measured on 100K-entry lists: 3.5x smaller
  (1.06 MB → 0.30 MB) and 3.7x faster to read (5.5 → 1.5 ms); smaller lists
  alike. Corrupt input is an error, never a panic or a large allocation.
- **Migration:** V1–V3 files still load; an index is written as V4 by its next
  flush or rebuild. A version before 0.3.426 rejects a V4 file (and rebuilds
  the index from the documents).
- **Fixed with it:** the BM25 document lengths and the chunk → document
  mapping in the index metadata stored document ids as untagged JSON, which
  reloads an ObjectId as a String. V4 posting lists keep the id kind, so these
  two maps are now written with typed ids (`catalog_serde::pairs`, the
  catalog's `[tag, value, …]` form); the untagged pairs of older files still
  load. Without it an ObjectId document's length was not found after a reload
  and its BM25 score changed (found by the round-trip test).

### Fixed — Auto-embed re-embed: no mixed vector space while it runs (ironbase-core 0.3.425, mcp-server v1.0.623)

Hybrid search review 2026-10-17, D3 (design and the new config field approved
by the owner).

- **Symptom:** during a forced re-embed (model, preprocessing or dimension
  change) vector search ran over a mix of old- and new-model vectors; after a
  dimension change the old vectors were removed up front, so the vector lane
  found nothing until the re-embed reached a document.
- **Root cause:** one vector field and one index held both spaces, and the
  query is always embedded with the new model.
- **Fix:** new `AutoEmbeddingConfig.reembed_field` (`#[serde(default)]`).
  When the target field has a vector index, a re-embed also writes every new
  vector (and its source hash, D4) into the shadow field
  `<target_field>__next`, which gets an index with the target's metric and
  HNSW parameters. While `reembed_field` is set, every vector search on the
  target field (MCP `vector_search`, the hybrid / `search` vector lane, Rhai)
  uses the shadow index: new space only, with a coverage that grows as the
  re-embed proceeds. Inserts and updates meanwhile write both fields. The
  target's own index is not searched meanwhile, so a new dimension rebuilds it
  at the start. Completing the re-embed records the new model and clears
  `reembed_field` in one config write — searches switch back to the target,
  now complete in the new space — then the shadow index and fields are removed
  (an interrupted cleanup is finished at startup). Costs while it runs: a
  second index and a second copy of each new vector. Without a target vector
  index nothing changes. `auto_embed_status` shows `reembed_field`; the
  `search` tool's output leaves the shadow fields out.

### Added — Auto-embed: source hash next to every embedding (mcp-server v1.0.622)

Hybrid search review 2026-10-17, D4 (field approved by the owner).

- **New document field `<target_field>_source_hash`** (e.g.
  `embedding_source_hash`): the first 64 bits of the SHA-256 of the text the
  embedding was made from, as 16 hex digits. Written with the vector by every
  auto-embed path (`insert_one`, `insert_many`, re-embed after an update,
  backfill and forced re-embed); removed with it (source emptied, a vector the
  new model cannot replace, a dimension change).
- **Use:** an update that writes the source field again with the same text no
  longer re-embeds the document (one provider call saved); a changed text is
  re-embedded and the hash updated. Documents embedded before this version
  have no hash and are re-embedded on their next source update, as before.
- The `search` tool leaves the field out of its output (and unparsed, T2);
  `hybrid_search` / `find` return it like any other field.

### Performance — Hybrid search: embeddings left unparsed when the output drops them (ironbase-core 0.3.423, mcp-server v1.0.621)

Hybrid search review 2026-10-17, T2. Measured on 20K chunks with a
768-dimensional embedding (~15 KB of a 15.8 KB document), 200 candidates per
lane: vector lane 20.6 → 13.4 ms, fulltext lane 16.8 → 8.3 ms per query.

- **Root cause:** each lane parsed its candidates into full `serde_json::Value`
  documents, embedding included (~50 µs each), and the `search` tool then
  projected the embedding out (`{"embedding": 0}`); only MMR reads it.
- **Core:** a document read can skip top-level fields without building their
  values (`parse_document_skipping`, serde `IgnoredAny`; `_id`, `_collection`
  and `_tombstone` are always kept).
  - New `VectorSearchOptions { filter, exclude_fields }` and
    `CollectionCore::vector_search_with_options`; the T7 `_with_ctx` methods
    delegate to it.
  - `fulltext_search_ext` / `fulltext_search_multi_ext` skip, while parsing,
    the fields an exclusion `projection` drops, except the searched fields and
    those the filter reads (none for `$expr` / `$where` / `$**`).
- **MCP:** the hybrid lanes leave the vector field unparsed when the output
  projection drops it and MMR is off; Phase 2 of the document grouping skips
  the projection's excluded fields (it projects right away, after reading only
  `doc_id` / `_id`). Results are unchanged; calls without a projection (e.g.
  Rhai `db_hybrid_search`) still get the embedding.

### Fixed — Vector search ignored the request timeout and cancel (ironbase-core 0.3.422, mcp-server v1.0.620)

Hybrid search review 2026-10-17, T7.

- **Symptom:** `vector_search` / `vector_search_with_filter` (MCP `vector_search`,
  the vector leg of `search`/hybrid, Rhai `db_vector_search*`) ran to the end
  after the request deadline passed or the client cancelled; fulltext, fuzzy,
  find and count already stopped.
- **Root cause:** the vector paths took no `ExecutionContext`. Underneath,
  `FindCursor` checked nothing while reading: `find_streaming_with_options`
  accepted a cancel flag and deadline but only the eager id collection used
  them, so a lazy index or collection scan (a selective filter) could not be
  stopped — this also affected the aggregation document stream.
- **Fix:** `vector_search_with_ctx` / `vector_search_with_filter_with_ctx`
  (the old methods delegate with `None`, as `count_documents` does) check the
  context before the search, while the filter is resolved, while the allowed
  set is scored exactly (`HnswIndex::search_with_allowed` /
  `search_exact_among` take `Option<&ExecutionContext>` and return `Result`)
  and while the result documents load. `FindCursor` keeps the context of
  `find_streaming_with_options` and checks it per document read in every
  mode. The MCP adapter passes the request context. The bounded HNSW graph
  search itself is not interrupted.

### Performance — HNSW: vectorizable distance kernels, cached node norms (ironbase-core 0.3.421)

Hybrid search review 2026-10-17, T6. Measured on 20K × 384 and 10K × 768
random vectors (cosine, M=16, ef_construction=200): index build 247 s → 53 s
and 202 s → 35 s, search 1.83 ms → 0.63 ms and 1.97 ms → 0.64 ms per query,
self-retrieval unchanged (2000/2000).

- **Root cause (callgrind):** 93% of the build instructions ran in
  `simd::dot_product`, mostly from the neighbour-selection heuristic
  (node-to-node distances). The kernels summed into one running total, a
  serial chain of dependent additions that LLVM may not reorder under strict
  float semantics — so, contrary to the module docs, they never vectorized.
  `dot_product`, `squared_euclidean_distance` and `cosine_similarity` now
  keep 8 independent partial sums (`as_chunks`), added pairwise at the end.
  Results may differ from before in the last bits (summation order).
- **Cached norms:** each HNSW node keeps the L2 norm of its vector
  (runtime-only, `#[serde(skip)]`, set on insert/`upsert` and after every
  load path — the `.hnsw` format is unchanged); a search computes the query
  norm once. A cosine distance is then one dot product: build 1.4–1.6× faster
  than with the fast kernel alone. Node-to-node distances no longer clone the
  base vector. Zero-norm vectors still score 0.

### Fixed — Auto-embed: re-enabling with another model, and interrupted re-embeds the names cannot reveal (mcp-server v1.0.618)

Hybrid search review 2026-10-17, follow-ups T3 and D1 of F4.

- **`auto_embed_enable` with another model (T3):** enabling auto-embed on a
  collection whose target field already holds vectors, with a different
  model, preprocessing, dimension or source field, saved the new model and
  only backfilled documents *without* a vector — the old vectors stayed in
  the index next to new ones. It now keeps the old model recorded, sets
  `reembed_pending`, rebuilds the vector index first if the dimension
  changed (keeping its metric and HNSW parameters), and re-embeds every
  document (response: `"reembed": true`, `existing_documents` = all of
  them). A provider change counts too, and so does a vector index of another
  dimension (also without a previous config). A legacy config without a
  model name is not forced by the model comparison alone, as at startup.
  The pending marker is saved before the old vectors are removed (here and
  in the startup dimension change), so an interruption cannot leave an index
  that matches with no re-embed recorded. A still-pending re-embed stays
  forced even when no vector is left. Backfill jobs still running for the
  collection are cancelled (a cancelled job writes no further vectors). An
  explicit `dimension` other than the provider's configured one is checked
  with one embedding call and rejected if the provider returns another size.
- **`reembed_pending` (D1, new `AutoEmbeddingConfig` field, `#[serde(default)]`):**
  set before a forced re-embed starts (startup check and `auto_embed_enable`),
  cleared when the re-embed records the new model. While set, every startup
  restarts the re-embed — also in cases the stored names cannot reveal, e.g.
  an interrupted dimension change under the same model name. Shown by
  `auto_embed_status`. Existing metadata loads with `false`.
- Not covered: a re-embed interrupted under a version before F4 (v1.0.614)
  left no marker — start once with `--force-reembed`.
### Fixed — Test: `test_corrupted_data_end_offset_recovery` corrupted the wrong header field (ironbase-core 0.3.419)

The test wrote 0 at byte 24, assuming a hand-computed layout. The header is
bincode-serialized with fixed-width integers, so `data_end_offset` is at byte
52; byte 24 lies in `free_list_head` / `index_section_offset`. The test passed
without ever exercising the `data_end_offset` recovery. It now rewrites the
header through the real `Header` type and asserts the corruption landed, for
three values: beyond the file end and inside the header (both recovered by
the open-time validation, which must persist the fix at once — asserted), and
0 (repaired by the v2 → v3 migration in `load_metadata`). The recovery passes.

### Fixed — Fulltext: search during a checkpoint flush, posting lists re-read per query (ironbase-core 0.3.418)

Hybrid search review 2026-10-17 F6, plus a race found while fixing it.

- **Search during a two-phase flush lost disk postings.** The checkpoint's
  fulltext flush renamed the new `.ftidx` over the live file in Phase 2 (no
  lock), but installed the new `token_offsets` only in Phase 3 under the
  write lock. In between — while other indexes were still serializing, up to
  several seconds per checkpoint — searches read the new file at the old
  offsets and silently dropped every posting not still in memory (a probe:
  7 hits → 0). The rename now happens in `commit_flush`, under the write
  lock, together with installing the new offsets. Crash safety is unchanged
  (the temp file is complete and fsynced before the atomic rename; before the
  commit the old file and old metadata stay consistent).
- **Posting lists re-read on every query (F6).** A lazy (V2/V3) index read
  and JSON-parsed each query token's full posting list from disk for every
  lookup — several times per query (document frequency, scoring). Parsed
  lists now go to a bounded, per-index LRU **posting cache** (budget 1/16 of
  the RAM-based lazy threshold, ≈3–31 MB; a list over half the budget is not
  cached), cleared whenever the on-disk lists are replaced (flush, commit,
  new storage path, clear). No file-format change.
- `search`, `search_with_ctx` and `search_for_doc_ids_with_ctx` no longer
  allocate a `String` per (document, query token) pair for
  `matched_tokens`; only the returned top-k get them.
- **Not changed:** the JSON posting format, full-pass BM25 scoring (no
  WAND/MaxScore) and filter push-down — a binary posting format is a file
  format change and needs a separate decision.

### Fixed — HNSW checkpoint work no longer blocks searches (ironbase-core 0.3.417)

Hybrid search review 2026-10-17 F5.

- **Symptom:** while a checkpoint flushed or rebuilt a vector index, every
  search and every write on that collection waited. A flush serializes and
  fsyncs the whole graph; an orphan rebuild re-inserts every active vector
  single-threaded (measured ~2.3 ms per 64-dim vector: 20K vectors ≈ 48 s,
  tens of minutes at 1024 dims and 100K+ vectors). And any delete — even of
  a document without a vector — marked every vector index dirty, forcing a
  full `.hnsw` rewrite at the next checkpoint.
- **Root cause:** both ran under the collection's `IndexManager` write lock;
  `remove_document_from_indexes` marked vector indexes dirty unconditionally.
- **Fix:**
  - The vector flush is split into prepare (write, µs) → persist under an
    **upgradable read** lock, downgraded from that write lock without
    releasing it (searches run, writers wait, so no write or drop/recreate
    slips in before the index is marked clean) → complete (write, µs).
  - The orphan rebuild starts recording writers' changes (write lock, µs),
    copies the active vectors under a **read** lock, builds the new graph
    **without any lock** (`HnswIndex::rebuilt_from`), then replays the vectors
    writers changed meanwhile — removals first — and swaps it in under a short
    write lock. A rebuild whose index was dropped or recreated is discarded;
    none starts while the index is being built or already rebuilt.
  - A vector index is marked dirty only when a vector was actually removed.
- **Not changed:** the explicit / automatic compaction rebuild still runs
  under the write lock (operator-initiated or orphan-gated); cosine distance
  still computes the norms per comparison.

### Fixed — Auto-embed: an interrupted re-embed after a model change no longer leaves a mixed vector space for good (mcp-server v1.0.614)

Hybrid search review 2026-10-17 F4.

- **Symptom:** after an embedding model or preprocessing change, a re-embed
  job that was interrupted (restart, cancel, provider failure) or never
  started (job queue full) left the old model's vectors in the index, and
  later startups did not resume it. A dimension change recreated the vector
  index as `cosine` with M=16 / ef_construction=200, losing the user's metric
  and parameters.
- **Root cause:** the startup check saved the new model into the auto-embed
  config *before* starting the job, so after a restart the saved model
  matched the current one and no re-embed was detected.
  `handle_dimension_change` used hardcoded index parameters.
- **Fix:** the config's `model` / `preprocessing_version` keep describing the
  stored vectors until a forced re-embed handled every document; only then
  does the job record the new values (job result: `embedding_space_committed`),
  and only if no other auto-embed setting changed meanwhile. A run that is
  cancelled, stopped by the no-progress guard or never started is restarted
  by the next startup.
  - **Complete pass:** the forced pass pages over the `_id`-ordered catalog
    with skip; each page now re-reads one batch before the cursor and skips
    documents already handled (backing off further if needed), so deletes
    during the run no longer make it miss documents.
  - **Failed documents:** after the pass each one is re-read and its current
    source retried once; a document that still cannot be embedded (or has a
    vector but no source text) loses its old-model vector rather than
    staying in the index in the wrong space (`stale_vectors_removed`), so a
    single unembeddable text does not force a full re-embed on every
    startup. A provider failing a health check at that point is an outage:
    nothing is removed and the run counts as incomplete.
  - Batches of documents without source text no longer trip the no-progress
    stop, and a provider returning fewer vectors than texts counts as errors.
  - **Dimension change:** the index rebuilt for a new dimension keeps the old
    metric, `max_vectors` and HNSW parameters, and the stored `dimension`
    (which inserts are validated against) follows the provider right away —
    before, inserts failed with a dimension mismatch after a dimension change.
- **Not changed:** while the re-embed runs, queries still compare new-model
  query vectors with partly old-model document vectors; avoiding that needs a
  per-vector space marker or a second index (a new persisted field).
- **Upgrading:** a re-embed interrupted under an earlier version already
  recorded the new model, so it is not detected. If a model change was ever
  interrupted (or the collection predates model tracking), start once with
  `--force-reembed`. The same applies to an interrupted dimension change that
  kept the model and preprocessing names.

### Changed — Embedding HTTP client upgraded to ureq 3 (mcp-server v1.0.613)

- **Why:** ureq 2.x pulls in `webpki-roots` 0.26.11, which `cargo audit`
  flags as RUSTSEC-2026-0381 (distrusted emSign intermediates). 0.26.11 is a
  shim re-exporting the fixed 1.x line, so this was not exploitable, but it
  needed an audit ignore. ureq 3 depends on `webpki-roots` 1.x directly; the
  shim is gone from the dependency tree and the ignore is removed from
  `.cargo/audit.toml`.
- **Behaviour kept:** non-2xx responses are still read in full, so NaN
  detection, retry on 429/5xx and the API's error message in
  `HTTP <status>: <body>` work as before (`http_status_as_error(false)`).
  The success body is read without ureq 3's 10MB `read_json()` cap, as with
  ureq 2 — large native batches (e.g. OpenAI with 2048 texts) exceed 10MB.
- **Tests:** `call_api` against a local HTTP server: a success body over
  10MB, a 404 error body, a 500 NaN body, and a refused connection.

### Fixed — Search: grouped results merge overlapping neighbour chunks (mcp-server v1.0.612)

Hybrid search review 2026-10-17 H1 (remaining part).

- **Symptom:** `search` (and Rhai `db_hybrid_search` with grouping)
  returned a document's consecutive chunks as separate passages, so the
  chunk overlap (~100 characters by default) appeared twice and used the
  token budget twice. Flat mode merged them; grouped mode did not.
- **Root cause:** the adjacent-chunk merge ran only on the flat fused list;
  `build_doc_groups` assembles each document's chunks on its own and never
  merged them.
- **Fix:** the merge is generic over the item type and `build_doc_groups`
  merges each group's chunks (when `merge_chunks`, default on) before
  lifting and capping. Within a run the chunk earliest in the group order
  (the best one) carries the merged text, `chunk_merged` and
  `chunks_in_merge`; overlap and repeated table headers are removed as in
  flat mode. `max_chunks_per_doc` now counts merged passages.

### Changed — Hybrid search: standard RRF, the order no longer depends on `limit` (mcp-server v1.0.611)

Hybrid search review 2026-10-17 M3.

- **Symptom:** `search` / Rhai `db_hybrid_search` could rank the same
  documents differently depending on the requested `limit`: in the
  regression test a document found only by BM25 (rank 1) beat one found by
  both lanes (rank 3 each) at `limit: 1`, but not at `limit: 10`.
- **Root cause:** a lane that did not return a document counted as rank
  `internal_limit + 1`, where `internal_limit` is `limit` × 3 (× 20 when
  grouping). That penalty shrinks as `limit` grows, so it reordered
  documents without any new retrieval.
- **Change:** standard RRF (Cormack et al.): a missing lane contributes 0.
  Documents found by only one lane now score lower than before relative to
  documents both lanes found. `_vector_rank` / `_text_rank` are `0` for a
  lane that did not return the document (previously `internal_limit + 1`).

### Fixed — Fulltext: multi-field search orders equal scores deterministically (mcp-server v1.0.610)

Hybrid search review 2026-10-17 M2.

- **Symptom:** `fulltext_search_multi_ext` (multi-field `fulltext_search`,
  the multi-field lexical lane of `search` / `db_hybrid_search`) returned
  documents with equal scores in a different order on every call, and with
  a `limit` a different document set (e.g. chunks sharing a replicated
  title field all tie).
- **Root cause:** the per-document merged scores sat in a `HashMap` and the
  sort compared only the score, so ties kept the hash iteration order,
  which is randomised per map.
- **Fix:** score descending, `doc_id` ascending on ties, the same order as
  single-field search.

### Fixed — Recovery: a crash no longer leaves fuzzy/fulltext/vector indexes stale for good (mcp-server v1.0.609)

Hybrid search review 2026-10-17 F2.

- **Symptom:** after a crash, a vector (or fulltext/fuzzy) index created
  since the last checkpoint missed every document written after its
  creation, and stayed that way on every later reopen: in the regression
  test, `vector_search` found 8 of 12 documents, `fulltext_search` 0 of 3.
- **Root cause:** the index file written at creation carries watermark 0.
  On a dirty reopen with WAL ops pending, the replay guardrail refuses such
  a file (it cannot tell which ops it reflects) and falls back to the
  rebuild path, but `rebuild_indexes_from_catalog` rebuilds only *empty*
  indexes, so the loaded stale index was kept.
- **Fix:** when the non-btree WAL replay trips its guardrail or fails, the
  loaded fuzzy/fulltext/vector indexes are replaced with empty ones (the
  same creation used when the file is missing), so the rebuild covers
  them; the post-rebuild flush stamps a watermark, so later crashes replay
  instead of rebuilding.

### Fixed — Auto-embedding: updates that change the source field re-embed the document (mcp-server v1.0.608)

Hybrid search review 2026-10-17 F3 (update path).

- **Symptom:** with auto-embedding enabled, `update_one` / `update_many`
  that changed the source field (e.g. `content`) kept the embedding of the
  old text, so vector search ranked the document by content it no longer
  had. `update_many` never embedded; `update_one` only on upsert.
- **Root cause:** only `insert_one`, `insert_many` and the upsert branch of
  `update_one` called the auto-embedding code.
- **Fix:** when an update writes the source field (or a path above or below
  it, `$rename` included) and does not write the target field itself, the
  updated documents are re-embedded in batches of 64. `skip_if_exists` does
  not apply there (the existing vector is stale); a document whose source
  is gone or empty loses its embedding. `update_one` pins the update to the
  document the filter matched (`$and` with its `_id`), so the re-embedded
  document is the one that changed; `update_many` notes the matching ids
  before the update. The update is already stored when embedding runs, so
  an embedding failure is reported as `auto_embed_error` in the response
  instead of failing the call; `auto_embedded_count` reports the count.
- **Not covered:** documents already stale from earlier updates; the
  backfill skips documents that have an embedding (no source hash is
  stored). Re-embed them with `--force-reembed` or by re-setting the source.

### Fixed — Fulltext: stop words and stemming run before accent folding (mcp-server v1.0.607)

Hybrid search review 2026-10-17 F7. **Action needed: rebuild existing
fulltext indexes** (see below).

- **Symptom:** Hungarian (and other accented-language) fulltext search
  missed inflected forms whose suffix has an accented vowel: "házból"
  indexed as `hazbol` instead of `haz`, "tűzoltóságnál" as `tuzoltosagnal`
  instead of `tuzoltosag`; accented stop words ("és", "már", "után",
  "által", ...) were indexed instead of dropped.
- **Root cause:** the tokenizers folded accents first, then matched stop
  words and ran the Snowball stemmer, which both expect the accented word.
- **Fix:** lowercase → stop words → stemming → accent folding, in
  `tokenize`, `tokenize_case_sensitive`, `tokenize_raw`, highlighting and
  `analyze_text` (shared `stem_and_fold`).
- **Existing indexes:** an index built before this version holds the old
  tokens, so queries for the affected words (e.g. "házból") no longer match
  their old `hazbol` entries until the index is rebuilt. Rebuild each
  fulltext index with `index_drop` + `index_create` (same field and
  options). Indexes created from this version on need nothing.

### Fixed — Vector search: a selective filter returns the true nearest matches (mcp-server v1.0.606)

Hybrid search review 2026-10-17 H2.

- **Symptom:** `vector_search_with_filter` (the vector lane of `search` with a
  `filter`, and Rhai `db_vector_search_filter`) returned few or none of
  the nearest matching documents when the filter matched a small share of the
  collection: with 1% matching, 0 of the true top-10 in the regression test
  (the review measured recall 0.13 at 1%, 0.008 at 0.1%). Filters matching
  more than 100,000 documents silently ignored the rest.
- **Root cause:** the filter was applied only to the `ef_search * 3` nearest
  graph candidates, so a selective filter left most matching neighbours
  unseen; the pre-filter id set was capped at 100,000 in both the B-tree and
  the scan path.
- **Fix:** `HnswIndex::search_with_allowed` scores an allowed set no larger
  than the candidate budget exactly, and falls back to an exact scan of the
  allowed set when the graph search finds fewer than `k` allowed documents
  (O(k) memory, deterministic ties). The pre-filter collects every matching
  id, streaming the scan path instead of loading documents.

### Fixed — Search: document grouping keeps what only the vector lane found (mcp-server v1.0.605)

Hybrid search review 2026-10-17 H1.

- **Symptom:** `search` (and Rhai `db_hybrid_search` with grouping) dropped a
  document whose relevant chunk shares no word with the query, even when it
  was the best vector match; in a returned document, a chunk matched only by
  the vector lane was missing from its passages.
- **Root cause:** `build_doc_groups` took the top documents from the fused
  (vector + BM25) ranking, then rebuilt each document's chunks only from a
  BM25 re-query (Phase 2). A chunk without a BM25 hit was not in that
  result, and a document with no such chunk was skipped.
- **Fix:** every fused chunk of a top document is kept, in fused order with
  its full score shape; Phase 2 only adds the further BM25 chunks after them.
  Passages now start with the best fused chunk instead of the best BM25 one.

### Fixed — Storage: corrupt collection metadata JSON is recovered instead of failing the open (mcp-server v1.0.604)

WAL/recovery audit 2026-10-14 W9.

- **Symptom:** a database whose collection metadata JSON was damaged (a
  torn or overwritten metadata block) could not be opened:
  `Deserialization(Error("expected value", ...))`.
- **Root cause:** `read_collection_metas` passed the JSON parse error on as
  `Deserialization`; `StorageEngine::open` only treats `Corruption` and
  `Serialization` as recoverable, so it never reached the WAL snapshot or
  document-scan recovery.
- **Fix:** a metadata JSON syntax error or cut-off value is reported as
  `Corruption`, like the other metadata checks next to it. Well-formed JSON
  this build cannot map (e.g. a value a newer release added) stays
  `Deserialization` and still fails the open, since rebuilding over it
  would drop indexes and schemas; a read error stays an I/O error. The
  recovery scans (`rebuild_from_documents`, `rebuild_catalog_from_file`)
  now fail on a read error instead of treating it as the end of the data
  and persisting a partial catalog.

### Fixed — WAL: a commit reported as failed is no longer replayed after a crash (mcp-server v1.0.603)

WAL/recovery audit 2026-10-14 W8.

- **Symptom:** if the WAL fsync of a commit failed (or any WAL write after
  BEGIN), the caller got an error, but the transaction's entries — COMMIT
  included — stayed in the WAL. After a crash, recovery replayed the
  "failed" write.
- **Root cause:** `StorageEngine::commit_transaction_internal` returned the
  error from `append`/`flush` without removing what it had already logged.
- **Fix:** the commit records the WAL length before BEGIN
  (`WriteAheadLog::commit_mark`, after any repair a failed operation left
  pending) and, if logging or the fsync fails, cuts the WAL back to it
  (`WriteAheadLog::discard_after`, which replaces a pending cut from inside
  the commit). If that cut fails too, appends are refused until it
  succeeds, so the orphaned COMMIT cannot be followed by later entries.

### Fixed — WAL: a crash during a checkpoint or a failed append no longer loses or blocks WAL entries (mcp-server v1.0.602)

WAL/recovery audit 2026-10-14 W7, and the partial-append part of W6.

- **Symptom (W7):** a crash in the middle of a checkpoint's WAL trim
  (`retain_after`) could lose the entries it was meant to keep — the
  transactions after the index flush watermark. The next open then
  trusted index files that miss those writes.
- **Symptom (W6, partial append):** a WAL append that failed part-way (disk
  full) left its bytes in the file; every later entry followed an invalid
  record, so the database could not be opened and checkpoints failed.
- **Root cause:** `retain_after` truncated the WAL, then copied the kept
  entries back from `.wal.keep`, and `WriteAheadLog::open` ignored a leftover
  keep file. `WriteAheadLog::append` did not cut a failed write off.
- **Fix:** the kept entries are written to `.wal.retain.tmp`, fsynced and
  renamed to `.wal.retain` (directory fsync checked) before the WAL is
  touched; `open` restores the WAL from a published `.wal.retain` and
  discards an unpublished temp file. An older release's `.wal.keep` may be
  partial, so it is used only when the WAL is empty, otherwise deleted. A
  failed append truncates the WAL back to where the entry started. If that
  truncation or a restore fails, appends are refused until the repair
  succeeds (retried on the next append or checkpoint), so no entry can
  follow a partial record or be overwritten by the retained entries.
  `ironbase-backup restore` removes stale retain/keep files at the target.

### Fixed — WAL: a long WAL or one ending in garbage no longer stops the database from opening (mcp-server v1.0.601)

WAL/recovery audit 2026-10-14 W5, W6.

- **Symptom (W5):** a WAL with more than 1 000 000 entries failed the open
  with `OutOfMemory("WAL recovery aborted: too many entries ...")`, however
  little memory it needed; the only way in was deleting the WAL and its
  committed transactions.
- **Symptom (W6):** a WAL ending in an invalid record failed the open with
  `WALCorruption`. A crash leaves such a tail when the file grew but its
  blocks hold zeros, or when only part of a record reached the disk (bad
  checksum); only a tail cut short was tolerated.
- **Root cause:** `WriteAheadLog::recover` capped the entry count instead
  of the memory it holds. `WALEntryIterator` returned `WALCorruption` for
  any invalid record (unknown type, oversized length, bad checksum) without
  telling a torn tail from damage inside the log.
- **Fix:** `recover` aborts only when the entries held exceed a quarter of
  the available RAM (1 GB when it cannot be detected). An invalid record
  with no valid record after it ends the log, logged with the discarded
  byte count; recovery rewrites the WAL, which drops it. An invalid record
  followed by a valid one is still `WALCorruption`, so committed
  transactions after damage are never skipped silently.

### Fixed — WAL: a drop or rename during an open transaction no longer brings the collection back (mcp-server v1.0.600)

WAL/recovery audit 2026-10-14 W4.

- **Symptom:** an explicit transaction wrote to `users`, another thread
  dropped (or renamed) `users`, then the transaction committed: the commit
  failed with `CollectionNotFound` after its other operations were already
  applied, and after a crash the dropped collection came back with the
  transaction's documents.
- **Root cause:** `drop_collection`, `force_drop_collection` and
  `rename_collection` did not wait for the transaction write lock, so they
  ran between the transaction's buffered writes and its commit. The storage
  commit then wrote BEGIN/operations/COMMIT to the WAL and fsynced it before
  applying the operations; applying stopped at the missing collection, and
  crash recovery replayed the whole committed transaction, recreating the
  collection.
- **Fix:** drop, force-drop and rename hold the write lock shared like an
  auto-commit write: they wait for an open transaction to commit or roll back
  (5 s timeout) and keep new ones out until done. The storage commit checks
  that every collection it touches exists before anything reaches the WAL,
  so such a commit fails without writing anything.

### Fixed — MCP jobs: a cancelled job stays cancelled instead of running forever (mcp-server v1.0.599)

MCP audit 2026-10-14 M3.

- **Symptom:** `embed_job_cancel` on a running backfill left the job in
  `running` ("Cancelled" as its progress message) for good: it held one of
  the `MAX_CONCURRENT_JOBS` slots, so new jobs were refused once enough
  cancelled jobs piled up, and cleanup never removed it. A cancelled compact
  job ended as `completed`.
- **Root cause:** `Job::update_progress` (and `complete` / `fail`)
  overwrote any status. The backfill worker reports
  `update_progress(.., "Cancelled")` when it notices the cancel, and the
  compaction progress callback and its final `complete_job` run after the
  cancel too, so the terminal `Cancelled` was replaced.
- **Fix:** a terminal status (`completed`, `failed`, `cancelled`) is final:
  `set_status`, `cancel`, `complete` and `fail` are no-ops on it, and
  `update_progress` only updates the item counters. `is_cancelled` reports a
  job missing from the manager (cleaned up after its cancel) as cancelled,
  so its worker stops; the backfill's per-document fallback checks the
  cancel before each embedding call.

### Fixed — C#/FFI: a Rust panic returns an error instead of aborting the .NET process (mcp-server v1.0.598)

C# audit 2026-10-14 C1.

- **Symptom:** any panic below the FFI layer (core bug, unexpected input)
  killed the whole .NET application ("panic in a function that cannot
  unwind", exit 134); no exception reached C#.
- **Root cause:** none of the 64 `extern "C"` functions caught panics, and a
  panic unwinding out of an `extern "C"` function aborts the process.
- **Fix:** every exported function runs its body inside the new
  `ffi_guard`, which catches the panic, sets the last error ("Internal error
  (panic): …") and returns the function's error value (`Unknown` (-99),
  null, 0 or nothing); C# raises `IronBaseException` from it. A test fails
  if a new export is added without the guard.
- **Also:** C# `Builders<T>.Filter.And()` with no filters now builds `{}`
  (match all) instead of `{"$and": []}`, which the engine rejects as an
  invalid query since v1.0.506; `EdgeCaseTests.Filter_EmptyAndFilter` failed
  on it (the .NET CI job only runs when `IronBase.NET/` or
  `bindings/csharp/` changes).

### Fixed — a closed database handle dropped after a reopen no longer overwrites the file (mcp-server v1.0.597)

Python audit 2026-10-14 P1.

- **Symptom:** in Python, `db.close()` and then `IronBase(path)` again, with
  the old object freed by the GC only later: the writes of the reopened
  database were lost (its documents and new collections disappeared on the
  next open).
- **Root cause:** `DatabaseCore::close()` set `is_closed`, so the
  `DatabaseCore` Drop skipped its flush, but the inner `StorageEngine` Drop
  still ran in full: it wrote its stale in-memory metadata and header,
  cleared the WAL and marked a clean shutdown, over the file the new
  instance had written since.
- **Fix:** a completed `close()` calls the crate-internal
  `RawStorage::mark_closed()`; the `StorageEngine` Drop then does nothing
  (everything was persisted and the lock released by `close()`; marked only
  after a successful unlock). A second `close()` on the same handle is a
  no-op: it used to checkpoint the stale state again over a reopened
  instance. Affects every binding (Python, C#, Rust).

### Fixed — Rhai scripts: aggregate memory budget, smaller per-string limit (mcp-server v1.0.596)

MCP audit 2026-10-14 M5 follow-up (Sourcery review on #188).

- **Symptom:** a script keeping many individually allowed values alive
  (`let s = <100 MB string>; for i in 0..1000 { a.push(s + i) }`) allocated
  ~100 GB in a few thousand operations and could abort the server process.
- **Root cause:** Rhai limits each string, array and map, not the total live
  data; one string could reach `max_result_size` (up to 100 MB).
- **Fix:** (a) one script string is capped at `MAX_SCRIPT_STRING_SIZE`
  (8 MB, or `max_result_size` if lower), bounding what one operation
  allocates; (b) every `MEMORY_CHECK_INTERVAL` (5 ms) the progress callback
  compares the process allocation (jemalloc / `GetProcessMemoryInfo`) with
  its value at the script start, and stops the script when the growth
  passes half of the memory available at start ("Script stopped: process
  memory grew past its budget"). The available memory is taken from the
  cgroup limit when lower (containers); a final check after evaluation
  catches growth after the last periodic probe; a failed allocator read
  (0 bytes) is treated as unmeasurable, not as a reading.

### Fixed — Rhai scripts: enforced timeout, capped operation limit, value size limits; HNSW cache path stays in the database directory (mcp-server v1.0.595)

MCP audit 2026-10-14 M4–M6.

- **M4 — symptom:** `script_exec` with `max_operations: 9e18` and `loop {}`
  ran until the process was killed; `timeout_ms` had no effect.
- **M4 — root cause:** the caller's `max_operations` was used uncapped, and
  `timeout_ms` was never checked on the execution path; the MCP request's
  cancel flag did not reach the Rhai progress callback.
- **M4 — fix:** `max_operations` is capped at `MAX_OPERATIONS` (100× the
  default); the progress callback stops the script at `timeout_ms` ("Script
  execution timed out after N ms") and on the request's cancel flag.
- **M5 — symptom:** a script doubling a string (`s += s` ~40 times) or an
  array aborted the server process on allocation failure.
- **M5 — root cause:** the Rhai engine had no string/array/map size limits;
  `max_result_size` was checked only on the final result.
- **M5 — fix:** `set_max_string_size(max_result_size)`, and
  `MAX_SCRIPT_COLLECTION_SIZE` (1,000,000) for arrays and maps.
- **M6 — symptom:** a vector index on collection `../out/pwn` wrote its HNSW
  cache file outside the database directory.
- **M6 — root cause:** the `.hnsw` file name was built from the unvalidated
  index name (which embeds the collection name), in two places
  (`vector_ops` and `IndexManager::build_vector_cache_path`).
- **M6 — fix:** one shared `IndexManager::vector_cache_file_name()`: a name
  that is a plain path component (dotted field names too) keeps
  `{index}.hnsw`, so existing caches stay valid; any other name is sanitized
  like the other index files, with a `_{hash}` suffix that a kept name can
  never end in (no collision between the two forms). Only the file name
  component is joined to the database directory.
- **M4 follow-up:** a script stopped by the timeout or by the request's
  cancel flag reports "timed out" / "cancelled" (the timeout label comes from
  the progress callback, not from elapsed time), and `run_with_timeout`
  carries the request's execution context to its worker thread.
### Security — MCP: `resources/read` authorized; ACL checks the tool's real target (mcp-server v1.0.594)

MCP audit 2026-10-14 M1, M2.

- **M1 — symptom:** an HTTP client that only called `initialize` (no API key)
  could `resources/read` `ironbase://collections/_system.api_keys` and get the
  first API key in plaintext; also `_system.scripts` code, the first document
  of any ACL-denied collection, and `ironbase://stats` (loopback-only as a tool).
- **M1 — root cause:** the HTTP `resources/read` route called `read_resource`
  directly, without the API-key, localhost and ACL checks of `execute_tool`.
- **M1 — fix:** `IronBaseService::authorize_resource` maps the URI to the
  equivalent tool (`db_stats`, `find_one`, `schema_get`, `index_list`) and
  runs the same three checks before the read.
- **M2 — symptom:** an external (read-only) caller ran `script_exec` /
  `script_run` / `acl_list` by adding any readable `collection` argument;
  `collection_rename` was checked on a decoy `collection` instead of
  `old_collection`.
- **M2 — root cause:** `check_acl` checked the first collection found in the
  arguments and used the tool's `_system.*` scope only as a fallback.
- **M2 — fix:** a tool with a `_system.*` scope is always checked on that scope;
  any other tool on every collection its arguments name (`collection`,
  `old_collection`, `new_collection`). The builtin rule already made
  `_system.scripts` localhost-only; it now applies whatever the arguments are.
- **Test:** `engine::tests` (`test_decoy_collection_does_not_replace_system_scope`,
  `test_collections_from_args_lists_every_target`, `test_resource_read_is_authorized`).

### Fixed — crash recovery: metadata changes no longer clear the WAL; no index-history replay; metadata recovery keeps the WAL (mcp-server v1.0.593)

WAL/recovery audit 2026-10-14 W1–W3. Reproduced by simulated crashes
(database files copied while open).

- **W1 — symptom:** after a checkpoint, `insert_one("a", {k: 2})`, then the
  first insert into a new collection `b` (or creating an index, fuzzy/fulltext
  /vector index, schema or auto-embed config on any collection) and a crash:
  `count({})` = 2 but `find({k: 2})` = 0.
- **W1 — root cause:** these metadata changes persisted with
  `StorageEngine::flush()`, which clears the whole WAL without flushing the
  other collections' dirty indexes (the #28 fix covered only drop, rename and
  flags). The dirty reopen then replayed an empty WAL and trusted the stale
  index file. The same path cleared the WAL outside the persist gate, between
  a Safe insert's WAL commit and its storage write.
- **W1 — fix:** a metadata change persists with the new crate-internal
  `persist_metadata()` (metadata written, WAL kept); only checkpoint/close
  clear the WAL, after the index flush.
- **W2 — symptom:** with a unique index, an explicit transaction moving a key
  from one document to another (`x` on doc 1 → `y`, then `x` on doc 2) and a
  crash made the database unopenable: `IndexError("Duplicate key")`.
- **W2 — root cause:** the open re-applied the recovered `IndexChange`
  entries (index history) on top of the index already recovered from the
  operations, with errors propagated.
- **W2 — fix:** the `IndexChange` entries are no longer applied; the
  operation replay (`apply_op_to_btree`, idempotent, watermark-gated) covers
  the same transactions.
- **W3 — symptom:** 5 Safe inserts, a crash and a corrupted metadata length
  field: after the metadata recovery from the WAL snapshot only 1 document was
  left.
- **W3 — root cause:** `recover_metadata_from_wal` restored the snapshot
  (the state at the first write after the last flush) and then cleared the WAL.
- **W3 — fix:** the WAL is kept; `recover_from_wal` replays the committed
  transactions on top of the restored metadata.
- **Test:** `tests/wal_recovery_audit_tests.rs`.

### Documented — when `find_streaming` holds O(n) ids; catalog snapshot allocation is fallible (mcp-server v1.0.592)

Audit 2026-10-07 M9 (remainder), closed as a known limitation. Documents are
loaded in batches, but ids are streamed only for a file-backed collection with
a single contiguous-range, non-multikey index plan and no top-level logical
operator. Otherwise the ids are collected up front: from a catalog snapshot
without a plan (a narrower filter does not shrink it), from the index for
multi-range plans, by index or snapshot for top-level logical operators,
always for `MemoryStorage`, and a
multikey index cursor keeps a `seen` set. Streaming only this collection's ids
would need an ordered catalog; the existing file scan (`new_scan`, used when
the catalog is empty) reads the whole data area. See `docs/DOCUMENTED-BUGS.md`
→ *Ismert korlátok* and the `find_streaming` rustdoc.

- **Fixed:** `scan_documents_with_early_termination` reserved the catalog
  snapshot with `try_reserve`, dropped the reservation and then built the
  snapshot with an unchecked `collect()`, so an allocation failure could still
  abort. The reservation is now filled in place.

### Fixed — `$group` keeps `_id`s with colliding hashes apart (mcp-server v1.0.591)

Found while fixing the `distinct` hash collision (audit 2026-10-07 side note).

- **Root cause:** every `$group` path (streaming, streaming with context, and
  both index-based counts) keyed its groups on the 64-bit `value_hash` of
  `_id` alone, so two different `_id`s whose hashes collided were merged into
  one group with mixed accumulator values and one of the `_id`s.
- **Fix:** the groups are keyed on `GroupKey` (hash + value): the hash picks
  the bucket, keys are compared with `values_equal` (`1` and `1.0` still one
  group). The context's per-group `$push`/`$addToSet` counters stay keyed by
  the hash (they only bound memory).
- **Test:** `group_stage` unit test
  `test_group_key_hash_collision_keeps_groups_apart` (forced collision).
### Fixed — fuzzy search `skip` without a filter; `distinct` hash collisions (mcp-server v1.0.590)

Audit 2026-10-07 side notes.

- **Fuzzy skip — symptom:** `fuzzy_search_ext` with `skip` and no filter
  returned an empty or short page: 20 matches paged by 5 gave 5 in total.
- **Fuzzy skip — root cause:** without a filter only `limit` candidates were
  requested from the index, and `skip` was cut from those afterwards.
- **Fuzzy skip — fix:** the index is asked for `skip + limit` candidates
  (×10, at least 100, with a filter) and `skip` is applied in one place,
  after the filter, for both cases.
- **Distinct — root cause:** the scan path deduplicated on the 64-bit value
  hash alone, so a value whose hash collided with an earlier one was lost.
- **Distinct — fix:** the hash picks a bucket and the values in it are
  compared with `values_equal` (also `1` = `1.0`, as before).
- **Not changed:** `$group` still keys groups on the value hash alone
  (`group_stage.rs`); reported separately.
- **Test:** `tests/fuzzy_integration_tests.rs`
  (`test_fuzzy_search_skip_pages`), `distinct` unit test
  `hash_collision_keeps_both_values` (forced collision).

### Fixed — the query result cache is bounded in bytes (mcp-server v1.0.589)

Audit 2026-10-07 M9.

- **Symptom:** four different queries over 10 000 documents with 4 KB string
  `_id`s kept ~164 MB in the query cache; with its 1000 entries the cache
  could grow to tens of GB.
- **Root cause:** the cache was bounded only in entries (1000) and in ids per
  entry (10 000), not in bytes, so the id length multiplied straight through.
- **Fix:** the cache tracks the estimated bytes of its id lists and evicts
  LRU entries to stay within `QUERY_CACHE_MAX_BYTES` (64 MB); a larger result
  is not cached. `CacheStats` reports `bytes`.
- **Not changed:** `find_streaming` on a collection without a usable index
  still takes a snapshot of the collection catalog (O(n) ids, guarded by
  `try_reserve`), at most the size of the catalog already in memory.
- **Test:** `tests/shared_query_cache_tests.rs` (`cache_is_bounded_in_bytes`),
  `query_cache` unit tests.

### Fixed — dropped or renamed collections no longer come back from Batch-buffered inserts (mcp-server v1.0.588)

Audit 2026-10-07 T7 (follow-up).

- **Symptom:** in `DurabilityMode::Batch`, `insert_one("c", ..)` then
  `drop_collection("c")` and `flush()` brought `c` back (also after reopen);
  after `rename_collection("a", "b")` the buffered insert recreated `a`, and
  `b` missed it.
- **Root cause:** drop, force-drop and rename never flushed the Batch
  buffer, so the next flush persisted the buffered inserts under the dropped
  or old name.
- **Fix:** drop, force-drop and rename flush the buffered inserts
  (`flush_pending_writes`) after taking the collection write lock and before
  the persist gate (the flush takes the gate shared).
- **Test:** `tests/batch_drop_rename_tests.rs`.
### Fixed — indexed and unindexed queries agree beyond 2^53 and for large u64 (mcp-server v1.0.587)

Audit 2026-10-07 Q15.

- **Symptom:** `{"v": 9007199254740993}` (2^53 + 1) matched
  `v: 9007199254740992.0` by scan but not by index; with an index on `v`,
  `{"v": {"$lt": u64::MAX}}` missed `u64::MAX - 1` and `count({"v": u64::MAX})`
  counted it too.
- **Root cause (scan):** `compare_values` compared an integer with a float by
  turning both into f64, which is inexact above 2^53.
- **Root cause (index):** a u64 above i64::MAX becomes a lossy `Float` index
  key, so `u64::MAX` and `u64::MAX - 1` share one key; the planner used the
  index for such query values (and for implicit equality skipped the
  `is_indexable_value` check entirely).
- **Fix:** `compare_values` orders an integer against a float exactly
  (`cmp_int_float`). The planner uses an index only for numbers within
  ±2^53, where both key buckets are exact (`is_indexable_value`, now also
  applied to implicit equality and to range bounds); other numbers take the
  exact scan path. The index key format is unchanged.
- **Test:** `tests/index_numeric_edge_tests.rs` (find and count, index vs
  scan).
### Fixed — aggregation numbers (1 vs 1.0, integer arithmetic, `$sum` overflow) and `$unwind` options (mcp-server v1.0.586)

Audit 2026-10-07 A10–A13.

- **A10:** `1` and `1.0` were two `$group` keys, two `$addToSet` elements
  and two `distinct` values: `value_hash` / `canonical_json_string` spelled
  numbers with `to_string`. An integral float within ±2^53 is now spelled as
  its integer (`canonical_number_string`).
- **A11:** `$project` arithmetic ran in f64: integers above 2^53 lost
  precision and `3 + 4` gave `7.0`. `$add`/`$subtract`/`$multiply`/`$mod`/
  `$abs`/`$ceil`/`$floor` keep integers as checked i64 (an overflow or a
  float operand goes to f64); `$divide` stays a double, as in MongoDB.
  **Behaviour change:** integer arithmetic now returns integers; six unit
  tests that asserted the float result were updated.
- **A12:** `$sum` saturated silently at i64::MAX on overflow; it now
  promotes the sum to a double, as MongoDB does (`add_to_sum`).
- **A13:** `$unwind` with `preserveNullAndEmptyArrays` set the field to
  null for an empty array or a missing field and left `includeArrayIndex`
  out, and a scalar got index 0. Now (MongoDB): an empty array's field is
  removed, a missing field stays missing, null stays null, and the index is
  null for all of them and for a scalar. Both execution paths share
  `preserved_doc` / `scalar_doc`.
- **Test:** `tests/aggregation_numeric_unwind_tests.rs`.

### Fixed — `$expr` `$eq`/`$ne` across types, objects and missing fields; `$type` on array elements (mcp-server v1.0.585)

Audit 2026-10-07 O8, O9.

- **O8 — symptom:** `{"$expr": {"$ne": ["$a", "$b"]}}` was false for
  `a: 1, b: "1"`, and `$eq` was false for two equal objects or two missing
  fields.
- **O8 — root cause:** `$eq`/`$ne` went through the ordering comparison
  (`compare_values`), which gives no answer across types, for objects or
  for a missing field; no answer made every comparison false.
- **O8 — fix:** `$eq`/`$ne` use `values_equal` (numbers by value, objects
  and arrays deeply); a missing field equals only another missing field.
  `$gt`/`$gte`/`$lt`/`$lte` are unchanged (false for a missing field or
  mixed types, as `test_expr_missing_field` documents).
- **O9 — symptom/root cause:** `{"t": {"$type": "string"}}` did not match
  `t: ["x", 1]`: `$type` looked only at the value itself.
- **O9 — fix:** an array field also matches when one of its (non-array)
  elements has the type, as in MongoDB; `"array"` still matches the array.
- **Test:** `tests/expr_type_operator_tests.rs`.

### Fixed — index flushes and compaction no longer freeze collection create/drop and the MCP server (mcp-server v1.0.584)

Audit 2026-10-07 T4, T6.

- **T4 — symptom:** a collection create waited 900 ms for an index flush
  stuck on another collection, and every reader of the collection map
  waited behind it.
- **T4 — root cause:** the index-flush passes (checkpoint, compaction,
  the WAL-clearing `flush_all_index_managers`) held the `index_managers`
  map's read lock for the whole flush; a waiting map writer (collection
  create/drop) blocks new readers.
- **T4 — fix:** the passes work on a snapshot of the map
  (`index_managers_snapshot`). A new internal `index_flush_lock` serializes
  them with dropping and renaming a collection's index files, which the map
  lock used to do implicitly, so a flush never writes a dropped
  collection's files back.
- **T6 — symptom:** in the MCP server a drop/rename during a compaction
  froze the whole server until the compaction ended.
- **T6 — root cause:** the adapter took `db.write()` for drop, force-drop
  and rename while the non-blocking compaction holds `db.read()` for its
  whole run; the pending writer blocked every other request.
- **T6 — fix:** the adapter takes `db.read()` for them (the core
  synchronizes them itself), and the core fails a drop/rename while a
  compaction runs (`OperationNotAllowed`), by holding the compaction flag
  for its duration; a compaction started during a drop/rename fails with
  "Compaction already in progress".
- **Behaviour change:** dropping or renaming a collection during a
  compaction is an error instead of a wait.
- **Tests:** `database::maintenance::lock_hold_tests`.

### Fixed — unindexed `count` and `find` no longer stall writers for the whole scan (mcp-server v1.0.583)

Audit 2026-10-07 T5.

- **Symptom:** a concurrent insert waited for an unindexed `count`
  (233 ms of a 238 ms scan) or for the document load of a sorted `find`
  (354 ms) to finish.
- **Root cause:** `count_with_scan` and the `find_with_options` document
  load held `storage.read()` for the whole scan, including JSON parsing and
  query matching, so every writer waiting for `storage.write()` stalled.
- **Fix:** both hold the lock per chunk of 1000 documents, only while the
  chunk's bytes are read; each chunk looks its offsets up in the current
  catalog (a compaction between chunks moves documents), as
  `scan_documents_in_batches` already does. Parsing and matching run
  without the lock.
- **Test:** `tests/scan_lock_release_tests.rs`.

### Fixed — `$text` `$caseSensitive: true` compares letter case (mcp-server v1.0.582)

Found while fixing audit 2026-10-07 O6.

- **Symptom:** `{"$text": {"$search": "Rust", "$caseSensitive": true}}`
  matched "likes rust".
- **Root cause:** `text_matches` passed `!case_sensitive` as the
  tokenizer's `accent_folding`, and `fulltext::tokenize` always lowercases,
  so the flag only turned accent folding off.
- **Fix:** with `$caseSensitive: true` the `$text` match tokenizes with the
  new `fulltext::tokenize_case_sensitive`: stop words and stemming work on
  the lowercased word, and the stem takes back the word's letter case
  ("Developers" → "Develop"). Accent folding stays off for it, as before;
  the default (case-insensitive) match and the fulltext index are unchanged.
- **Test:** `test_text_operator_case_sensitive` (`query/operators/mod.rs`).

### Fixed — extended form of `$text` / `$startsWith` / `$endsWith` / `$contains` (mcp-server v1.0.581)

Audit 2026-10-07 O6.

- **Symptom:** the documented extended forms, e.g.
  `{"name": {"$startsWith": {"$value": "Al", "$caseSensitive": true}}}` or
  `{"bio": {"$text": {"$search": "...", "$language": "english"}}}`, failed
  with `Unknown query operator: $value` (`$search`) in every query path.
- **Root cause:** `Query::validate_query_operators` recursed into the
  operator's value and took the option keys for query operators.
- **Fix:** for these four operators the validator checks the option keys
  against the ones the operator reads (`$search`, `$language`,
  `$caseSensitive` for `$text`; `$value`, `$caseSensitive` for the others)
  instead of recursing; an unknown option is still an error.
- **Test:** `tests/text_operator_extended_form_tests.rs` (find, count,
  delete_many).

### Fixed — `find` deep-skip sort and `distinct` memory are bounded (mcp-server v1.0.580)

Audit 2026-10-07 M6, M7.

- **M6 — `find` with sort + limit and a deep `skip`:** the top-k heap holds
  skip + limit full documents, but the byte limit was applied only to the
  final ≤limit page, so a deep skip grew without bound (and with no explicit
  cap there was no check at all). `TopKHeap` now tracks the estimated size of
  the documents it holds (`retained_bytes`), and both find paths
  (`find_with_options`, `find_with_hint_ext`) check it during the scan
  against the explicit `max_response_bytes`, or the RAM-derived
  `calculate_safe_response_limit()` (`check_topk_bytes`).
- **M7 — `distinct`:** collected every distinct value without a byte limit,
  on both the scan and the index path. Both now fail past the RAM-derived
  limit (`estimate_json_size`, as the `find` response limit).
- **Behaviour change:** a sort with a deep `skip` whose working set exceeds
  the limit, and a `distinct` whose values exceed it, now fail with
  "Response size limit exceeded" instead of growing memory.
- **Tests:** `tests/find_topk_distinct_memory_tests.rs` (both find paths),
  `collection_core/distinct.rs` unit tests (scan and index path).

### Fixed — aggregation `$skip`/`$limit`, `$group` count, `$min`/`$max`, `$project` dot paths (mcp-server v1.0.579)

Audit 2026-10-07 A5–A9.

- **A5 — `$skip`/`$limit` beyond the document limit:** the early `$limit`
  was capped at `doc_limit - skip`, so a pipeline needing more documents than
  the limit silently returned a shorter (or, with a large `$skip`, empty)
  result. Needing more documents than the limit is now an error, like any
  other pipeline. Two unit tests that asserted the truncated result were
  updated.
- **A6 — `$skip`, `$match`/`$project`, `$limit`:** early-limit detection
  treated `$match` as transparent and set skip + limit as the context's
  document limit, so the pipeline failed with a bogus limit error as soon as
  `$match` filtered a document. The streamable prefix (`$skip`, `$limit`,
  `$match`, `$project`) is now applied per document in pipeline order,
  stopping at a used-up `$limit`, on both execution paths
  (`materialize_streamable_prefix`).
- **A7 — `$group` behind `$sort`/`$unwind`:** the `$group` counted its input
  documents again although they were counted when loaded, halving the
  document limit (and holding unwound documents to it). It now only checks
  the deadline.
- **A8 — `$min`/`$max`:** a leading null stuck (null vs. anything was
  incomparable) and mixed types depended on document order. Null is now
  ignored like a missing value and mixed types follow the `$sort` order
  (`compare_for_sort`), in all three implementations (one `fold_extremum`).
- **A9 — `$project` dot paths:** an exclusion like `{"a.b": 0}` was ignored
  and an inclusion through an array (`{"items.x": 1}`) dropped the field.
  Both now follow MongoDB, inside arrays element by element.
- **Tests:** `tests/aggregation_limit_skip_tests.rs` (both execution paths),
  `tests/aggregation_minmax_project_tests.rs`.

### Fixed — fuzzy/fulltext/vector index build racing concurrent writers (mcp-server v1.0.578)

Found while fixing audit 2026-10-07 T2 (which covered only the B+ tree).

- **Symptom:** `create_fuzzy_index` / `create_fulltext_index` while other
  threads update or delete documents left phantom (deleted) and stale
  (pre-update) entries and, for fuzzy, duplicates (1515 entries for 1500
  live documents). `create_vector_index` lost every write made during the
  build (1333 nodes for 2925 live documents).
- **Root cause:** the builders scan the documents in batches without a lock
  and add each scanned version afterwards; a writer that changed the document
  in between had already updated the index, so the scan re-added the old
  version. The vector index was built off to the side and registered only
  at the end, so writers never saw it during the build.
- **Fix:** the T2 mechanism for all three: `FuzzyIndex`, `FulltextIndex`
  and `HnswIndex` get an in-memory (not persisted) `build_touched` set;
  during a build the writers' insert/remove record their documents and the
  build's `build_insert` skips them. The vector index is now registered
  before the scan (writers maintain it) and is dropped if the build fails.
- **Test:** `tests/search_index_build_concurrency_tests.rs`.

### Fixed — `insert_one_tx` keeps a supplied `_id` (mcp-server v1.0.577)

Found while fixing audit 2026-10-07 T1.

- **Root cause:** `CollectionCore::insert_one_tx` always assigned the next
  auto id and overwrote the caller's `_id` (`insert_one` keeps it). Inside a
  transaction a document could not be inserted under a chosen `_id`.
- **Fix:** one `assign_document_id` for every insert path (`insert_one_raw`,
  `insert_one_prepare`, `insert_one_tx`; the first two were duplicates): the
  supplied `_id` is parsed and kept, `last_id` stays above numeric ids, an auto
  id is written into the document. The transaction path also rejects an `_id`
  that is live, or already inserted earlier in the same transaction.

Regression test: `tests/transaction_custom_id_tests.rs`.
### Fixed — aggregation `max_memory_mb` is enforced (mcp-server v1.0.576)

Audit 2026-10-07 M3.

- **Root cause:** `AggregationLimits::max_memory_mb` was defined and scaled
  by RAM tier but never checked; only document counts were. A few large
  documents (or a `$unwind` that copies each document per array element)
  could exceed any memory budget. Reproduced: ~4 MB of documents through
  `$project` / `$sort` / `$unwind` under a 1 MB budget succeeded.
- **Fix:** `AggregationLimitContext::charge_bytes` charges the estimated size
  (`find_options::estimate_json_size`, as the `find` byte limit uses) of every
  document an aggregation materializes — its result list in both execution
  paths (`execute_with_context`, `execute_streaming_with_limits`) and each
  `$unwind` copy — and fails with "Aggregation exceeded memory limit" past
  `max_memory_mb`. A streaming `$group` holds no documents and is not charged.
- Behaviour change: an aggregation that materializes more than its tier's
  `max_memory_mb` (64 MB to 4 GB by RAM, `aggregate_auto`) now errors
  instead of growing.

Regression tests: `tests/aggregation_memory_limit_tests.rs`.

### Fixed — `update_many` memory: old + new only (mcp-server v1.0.575)

Audit 2026-10-07 M2.

- **Root cause:** `update_many_prepare` kept, for every modified document
  until the persist phase, the old and new `Document`, the old and new
  `Value`, a tombstone (a full copy of the old document) and the new JSON
  string; the WAL path then deep-copied old and new again into `Arc`s.
  Measured: 6.2 MB of modified documents -> 79.5 MB peak growth (12.8x).
- **Fix:** the prepared changes hold only `(doc_id, Arc<old>, Arc<new>)`,
  shared with the WAL operations (`Arc::clone`). Persist builds the index
  `Document`s per 256-document chunk and each tombstone / JSON line per
  document. `update_many_raw_with_docs` (the non-WAL path, a duplicate of the
  same logic) now runs prepare + persist. Measured: 21.2 MB (3.4x), the floor
  being old + new for the atomic WAL commit.

Regression test: `tests/update_many_memory_tests.rs` (counting allocator).
### Fixed — fulltext and fuzzy index files reload after a crash (mcp-server v1.0.574)

Found while fixing audit 2026-10-07 T1 (also an audit side note).

- **Fulltext root cause:** after a flush, inserts append document tokens past
  the `.ftidx` metadata (their offsets stay in memory until the next flush).
  After a crash those bytes remain, and the loader read the metadata with
  `serde_json::from_reader`, which rejects anything after the JSON value
  ("trailing characters"). Every dirty reopen therefore rebuilt the fulltext
  index from all documents, and the watermark-based WAL replay never ran.
- **Fulltext fix:** the metadata is read as one JSON value, ignoring the
  unreferenced tail (WAL replay adds those documents again).
- **Fuzzy root cause:** `CollectionCore::create_fuzzy_index` created the
  index without a storage path, so a checkpoint never wrote its `.fzidx`
  (only a later reopen gave it a path). Every reopen after a crash rebuilt it.
- **Fuzzy fix:** created with a `.fzidx` path, like `create_fulltext_index`.

Regression tests: `fulltext::tests::test_load_after_unflushed_appends`,
`database::wal_replay_tests::fuzzy_index_file_written_at_checkpoint_and_replayed`.
### Fixed — `rename_collection` / `drop_collection` concurrent with writers (mcp-server v1.0.573)

Audit 2026-10-07 T3.

- **Root cause:** `rename_collection` (and both drops) took the persist gate
  but not the collection's write lock. A writer that had looked up the
  collection before the rename kept writing to the old `IndexManager`, which
  the rename then discarded, so the new name's index (reloaded from the
  flushed files) missed the change; the writer's WAL entry, written after the
  rename cleared the WAL, named the old collection, and a crash recovery
  resurrected it. Reproduced: an indexed document not found through the
  renamed collection's index, and `["old", "new"]` after a crash.
- **Fix:** rename and drop take the collection's write lock before the
  persist gate (the order writers use), so they wait for the in-flight writer
  and later writers get `CollectionNotFound`. The rename also moves the
  collection's upsert lock to the new name.

Regression test: `database::wal_replay_tests::rename_collection_concurrent_with_updates`.

### Fixed — `create_index` concurrent with writers (mcp-server v1.0.572)

Audit 2026-10-07 T2.

- **Root cause:** `create_index` (also `create_compound_index`,
  `create_ci_index`) registered the empty index, then filled it from a
  batched document scan without holding a lock. Writers already maintained the
  new index meanwhile, so the scan raced with them: an insert added by both
  failed the build with a spurious `Duplicate key` (and the half-built index
  stayed registered); a scan that read a document before an update or delete
  re-added the old key afterwards, leaving stale or phantom entries.
- **Fix:** while an index is built, `BPlusTree` records the documents writers
  change in it (`build_touched`, in memory only). The scan skips those
  documents (the index already holds their current keys), and re-adding an
  existing entry is a no-op instead of a duplicate. A build that fails on a
  real unique violation drops the index.

Regression tests: `tests/index_build_concurrency_tests.rs` (a unique and a
non-unique build under concurrent update/delete/insert; on master the first
failed with `Duplicate key`, the second left ~20 phantom entries),
`index::tests::index_build_skips_documents_writers_touched`.
### Fixed — explicit transactions after a crash: index replay and reopen (mcp-server v1.0.571)

Audit 2026-10-07 T1, plus a reopen failure found while fixing it.

- **T1 root cause:** an explicit transaction got its tx_id at
  `begin_transaction`, but its operations reach the WAL only at commit.
  Auto-commits and a checkpoint in between could flush an index watermark
  above that id; crash recovery replays only tx ids above the watermark, so it
  skipped the transaction (reproduced: the transaction's vector was missing
  from the HNSW index after a crash).
- **T1 fix:** `commit_transaction` logs the transaction under an id taken at
  commit, while it holds the write lock exclusively (no auto-commit running),
  so the id is above every committed one. The caller's tx_id handle is
  unchanged.
- **Reopen failure (found while fixing T1, present on master):** a
  transaction committed after the last checkpoint, then a crash: `open`
  failed with `Duplicate key: ... (unique index)`. It applied the WAL's
  recovered index changes with a plain `btree.insert`, and the loaded `_id`
  index file already held the entry. The insert is now idempotent
  (`delete` + `insert`, as `recovery::apply_op_to_btree` does).

Regression tests (`database::wal_replay_tests`):
`explicit_tx_begun_before_checkpoint_is_replayed_*` (fulltext, fuzzy, btree,
vector), `explicit_tx_after_checkpoint_survives_crash`.

### Fixed — multi-key `$sort` keeps its key order (mcp-server v1.0.570)

Audit 2026-10-07 A3.

- **Root cause:** without serde_json's `preserve_order` feature a JSON
  object is a `BTreeMap`, so `{$sort: {b: 1, a: 1}}` already had its keys in
  alphabetical order when the pipeline was parsed: it sorted by `a`, then `b`.
- **Fix:** the workspace enables `preserve_order` (`serde_json::Map` is an
  `IndexMap`). Object keys keep the order they were written in: the `$sort`
  keys, and fields of nested objects in stored and returned documents.
  Top-level document fields still go through `Document.fields` (a `HashMap`).
  Map equality stays order-independent.
- Field removals use `shift_remove` (`$unset`, `delete_nested_value`,
  upsert `$unset`, `_collection` stripping, hybrid chunk metadata lifting):
  under `preserve_order`, `Map::remove` is a `swap_remove` and would move the
  last field into the removed one's place.

Regression tests: `multi_key_sort_keeps_key_order`,
`unset_keeps_nested_field_order` in `tests/aggregation_sort_match_tests.rs`.

### Fixed — aggregation `$sort` on mixed types, `$match` after `$group` (mcp-server v1.0.569)

Audit 2026-10-07 A1, A2.

- **A2 root cause:** the aggregation `$sort` compared values of different
  types as equal. That comparator is not transitive (`1 = "a"`, `"a" = 2`,
  but `1 < 2`), so the order was wrong and `sort_by` may panic on an
  inconsistent comparator; objects never sorted.
- **A2 fix:** one total order, `value_utils::compare_for_sort`, used by the
  `find` sort, the `find` top-k heap and the aggregation `$sort` (full and
  top-k): missing < null < numbers < strings < bools < objects < arrays, the
  order `find` already had; objects compare field by field.
- **A1 root cause:** `$match` built its Document with `Document::from_value`,
  which requires an int/string `_id`: after `$group` with an object, null or
  float `_id` it failed with a deserialization error. A document without
  `_id` got a fake `_id: 0`, so `{_id: 0}` matched it.
- **A1 fix:** the matcher gets the document's fields as they are.

Regression tests: `tests/aggregation_sort_match_tests.rs`.

### Fixed — Batch flush is all or nothing (mcp-server v1.0.568)

Follow-up of the 2026-10-08 Batch-mode audit (item B).

- **Root cause:** a flush commits the batch's WAL transaction, then persists
  the documents one by one. When one failed (I/O error, or a document whose
  `_id` / unique key was taken meanwhile by a path that bypasses the buffer),
  the flush wrote a WAL ABORT and stopped — but the documents it had already
  persisted stayed in storage and the indexes. Storage then disagreed with the
  WAL (recovery skips the transaction) and the rest of the batch was gone.
- **Fix:** `BatchFlusher::flush` persists per document and, on a failure,
  removes the documents it already persisted (`remove_document_by_id`:
  tombstone + de-index), then writes the ABORT. Storage, indexes and WAL
  recovery agree that the batch did not happen; the error is returned.

Regression test: `database::batch_flush::tests::persist_failure_rolls_back_the_whole_flush`.

### Fixed — `$pull` with a document condition is a query on each element (mcp-server v1.0.567)

Follow-up of audit 2026-10-07 (O2/O3 left `$pull` out).

- **Root cause:** `$pull` compared a document condition by deep equality and
  knew only 8 operators. `{$pull: {items: {name: "a"}}}` kept
  `{name: "a", qty: 2}`; MongoDB applies the condition "to each element as
  though it were a top-level object", like `$elemMatch`.
- **Fix:** `value_matches_condition` uses `element_matches`, extracted from
  `$elemMatch`: an operator-only condition applies to the element value, any
  other document condition is a query on each document element (dotted
  paths, `$or`/`$and`, all query operators incl. `$regex`, `$exists`); a
  scalar or array condition stays equality. The upsert document builder
  (`upsert.rs`) used its own exact-equality `$pull`; it now shares the same
  condition.
- Behaviour change (MongoDB-compatible): document conditions match elements
  with extra fields; `$regex` / `$exists` etc. are accepted instead of
  rejected.

Regression test: `test_pull_document_condition_is_a_query_on_each_element`.

### Fixed — Indexed sort, range, distinct and $group agree with the scan (mcp-server v1.0.566)

Audit 2026-10-07 Q1, Q12, Q13, Q14, A4.

- **Root cause:** a B+ tree index holds no key for a null / missing / object
  value (non-unique or sparse; a unique index files all three under `Null`),
  holds an array once per element (multikey), and orders every `Int` key
  before every `Float` key. The empty-filter sort, the index distinct and the
  index `$group` treated it as a complete, value-ordered copy of the field.
- **Q1 (critical):** an empty filter + sort on an indexed field dropped
  null/missing/object documents, duplicated multikey documents and ordered
  `1.5` after `10`. The index sort now runs only if the index holds every live
  document once under a non-null scalar key (`index_covers_every_doc`) and all
  keys are one type (`index_keys_single_type`); otherwise memory sort.
- **Q14:** a filtered sort through a multikey or case-insensitive index used
  the index order; it now sorts in memory.
- **Q12:** `{f: {$gt: 5, $lt: 10}}` lost `f: [3, 12]` on a multikey index (two
  elements satisfy the two bounds). The scan now uses the lower bound only and
  the post-filter decides.
- **Q13 / A4:** index distinct and index `$group` dropped null, object and
  whole-array values; they now run only under the same coverage condition.
- The coverage facts cost one index walk; `QueryCache::fact` caches them per
  collection write generation (measured: indexed sort + limit 10 on 50 000
  docs 0.07 ms/query, recomputed only after a write). A building index is no
  longer used for the empty-filter sort.

Regression tests: `tests/index_semantics_tests.rs` (every case with and
without an index).

### Fixed — Batch mode: read your writes, no lost acknowledged inserts (mcp-server v1.0.565)

Audit 2026-10-08 (found while fixing Q6).

- **Data loss (high):** a buffered insert was checked against storage and the
  indexes only, not against the other buffered inserts. A duplicate `_id` or
  unique key was acknowledged (`Ok`), and the next flush failed: the WAL
  transaction was aborted after part of the batch was already in storage, and
  the rest of the batch — other acknowledged inserts — was lost. The error
  surfaced on an unrelated later write. Now `BatchDocBuffer::check_and_track_keys`
  rejects the duplicate at insert time (all-or-nothing for `insert_many`).
- **Data loss (high):** `close()`, `checkpoint()` and dropping the database did
  not flush the buffer: acknowledged inserts still buffered were silently
  dropped on a clean shutdown. All three flush it now (before closing).
- **Read your writes:** buffered inserts were invisible to every read until
  the batch filled. Every `CollectionCore` handle now holds the database's
  `PendingWrites` (Batch mode only) and its read entry points (`find*`,
  `count_documents*`, `distinct*`, `aggregate*`, fuzzy/fulltext/vector search,
  `find_with_hint*`) flush that collection's pending inserts first — WAL
  first, then storage. Index creation flushes too. A transaction flushes the
  batch when it takes the write lock.
- `insert_many` over the batch size flushed midway after buffering every
  document but before adding all WAL operations — documents could be
  persisted ahead of their WAL commit. All WAL operations are added first now.
- Refactor: the flush lives in `database/batch_flush.rs` (`BatchFlusher`),
  shared by `DatabaseCore::flush_batch` and the per-collection read flush;
  `enter_auto_write_on` / `begin_auto_tx` are shared helpers.
- Speed (release, same machine): pure Batch inserts unchanged (~37K ops/s);
  interleaved insert + read on the same collection pays a flush per read.

Regression tests: `tests/batch_mode_read_your_writes_tests.rs`; Batch mode
added to `shared_query_cache_tests.rs`; `test_auto_commit::test_batch_mode`
updated to the new visibility contract.

### Fixed — Query cache shared per database: no stale results on a kept handle (mcp-server v1.0.564)

Audit 2026-10-07 Q6.

- **Root cause:** every `CollectionCore` handle had its own `QueryCache`, and a
  write invalidated only the cache of the handle that made it. A handle kept
  across writes made through `DatabaseCore` (which uses a fresh handle per
  call) or another handle served a stale `find` result — reproduced: after two
  matching inserts the kept handle still returned 200 hits instead of 202.
  A committed transaction invalidated no cache at all.
- **Fix:** one `QueryCache` per `DatabaseCore`, keyed and invalidated per
  collection, passed to every handle (`with_shared_indexes*`, like the shared
  IndexManager/Schema). `commit_transaction`, `drop_collection` and
  `rename_collection` invalidate it. A per-collection write generation
  (`QueryCache::generation` / `insert_if_current`) keeps a result computed
  across a concurrent write out of the cache. Results with more than
  `QUERY_CACHE_MAX_RESULT_IDS` (10 000) ids are not cached, bounding memory.
- **Speed** (release, 20 000 docs, same machine): repeated identical reads keep
  the cache gain (unindexed find ~17 ms vs ~69 ms without a cache, indexed
  ~0.33 ms vs ~0.8 ms); no measurable difference to the previous per-handle
  cache; write cost unchanged.
- Known, not changed: in `DurabilityMode::Batch` buffered inserts are not
  visible to `find` until the batch is flushed (independent of the cache).

Regression tests: `tests/shared_query_cache_tests.rs`.

### Fixed — find / find_one / count agree on every execution path (mcp-server v1.0.563)

Audit 2026-10-07 Q5, Q7, Q8, Q9, Q10, Q11.

- **Q5 (high):** `find_one` returned `None` for every `_id` operator query
  (`$in`, `$gt`, `$ne`, `$exists`): the `_id` fast path fell through to
  `return Ok(None)` when the value was not a plain id. `find_one` now delegates
  to `find_one_with_ctx`, which only short-cuts plain `_id` / `$in` lookups.
- **Q11:** the `_id` fast paths ignored `skip`/`limit` and returned or counted
  a document once per repeated `$in` id (`[1, 1]`, `[1, "1"]`). One shared
  `find_by_id_fast_path` (find, find_with_options, find_one, count) returns
  each document once; `find_with_options` applies skip/limit/projection.
- **Q7 (high):** the `$and` per-clause path collected each clause with the
  query limit before intersecting, so `find_one`/`limit` lost matches. Clauses
  are collected without a limit (ids only); skip/limit apply afterwards.
- **Q8 (high):** the `$or` per-clause path cut the union at `limit` before
  `skip` was applied, and `limit(0)` returned nothing. The union keeps
  `skip + limit` members.
- **Q9:** a `$regex` prefix with an index and `limit(0)` returned nothing.
  `collect_doc_ids_with_options` normalises `limit(0)` to "no limit" once.
- **Q10:** `find_with_hint` returned `[]` for `$eq`, `$in`, `$ne`, `$regex` and
  `$exists` (any non-range operator object became an equality on the Null
  key). The hint now uses the regular planner restricted to the hinted index;
  a predicate the index cannot serve is an explicit `IndexError`.

Regression tests: `tests/find_paths_consistency_tests.rs`.

### Fixed — MongoDB equality: null matches missing, `1 == 1.0`, index agrees (mcp-server v1.0.562)

Audit 2026-10-07 O4, O5, Q2, Q3, Q4 (high: indexed queries lost or
over-counted documents).

- **Behaviour change (MongoDB semantics, decided 2026-10-07):**
  - `{f: null}`, `{f: {$eq: null}}`, `{f: {$in: [null]}}`, `$gte`/`$lte: null`
    match null AND missing fields; `{f: {$ne: null}}` / `$nin: [null]` mean
    "has a non-null value".
  - Numbers compare by value: `{v: 1}` matches `1.0` (and vice versa), also
    inside arrays/objects and in `$in`/`$nin`/`$all`/`$pull` conditions.
- **Root cause (O4/O5):** `$eq`/`$ne`/`$in`/`$nin` used JSON equality
  (`PosInt(1) != Float(1.0)`) and treated a missing field as "not null", while
  the range operators already compared numerically.
- **Root cause (Q2/Q3/Q4):** the planner built index plans on the `Null` key,
  but a non-unique/sparse index stores no key for null or missing values and a
  unique/compound index also files objects/arrays under `Null`; the sparse
  `$exists: true` plan dropped null, `[]` and object values. A numeric
  equality looked up only one numeric bucket (`Int(1)`, not `Float(1.0)`).
- **Fix:** shared `eq_matches` / `in_matches` on top of
  `value_utils::values_equal`; hashed `$in` sets normalise integral floats;
  `compare_with_predicate` treats a missing field as null for a null bound.
  The planner drops every plan that uses the `Null` key
  (`QueryPlan::uses_null_key`) and no longer plans `$exists: true` on a sparse
  index; `PlanRanges` probes both numeric buckets (`numeric_twins`) for
  equality and `$in` keys.
- Not changed: a unique index still treats `1` and `1.0` as different keys;
  `{"a.b": null}` does not match an array element that lacks `b`.

Regression tests: `tests/null_numeric_equality_tests.rs` (find, count and
find_one without an index and with single, sparse, unique and compound
indexes); `plan_ranges` unit tests updated for the two-bucket lookup.

### Fixed — Request-controlled limits could abort the MCP server (mcp-server v1.0.561)

Audit 2026-10-07 M1, M4, M5, M8, M10.

- **M1 (high):** `topk_select` pre-sized its heap with
  `BinaryHeap::with_capacity(skip + k)`, where `k` is the caller's limit.
  `fulltext_search` with `limit: 1 << 40` tried to allocate ~44 TB and the
  allocation failure aborted the process (not catchable by `catch_unwind`), so
  one request stopped the server. The heap now grows with the items seen and
  `skip + k` saturates; MCP `fulltext_search` caps `limit` at
  `DEFAULT_QUERY_LIMIT` like `fuzzy_search`.
- **M4 (high):** a query repeating one word (`"apple " × 3000`) multiplied
  posting-list work and per-document `matched_tokens` (+325 MB for one
  request). Query tokens are de-duplicated (`tokenize_unique`) on every search
  path, including AND-mode token counting and highlights.
- **M5 (high):** MCP `vector_search` passed `limit` uncapped (a huge k walks
  the whole graph and loads every document); capped at `DEFAULT_QUERY_LIMIT`.
- **M8:** MCP `find` without `ScriptLimits` (stdio transport) had no response
  byte cap; it now falls back to `calculate_safe_response_limit()`.
- **M10:** hybrid search limit multiplications saturate instead of overflowing.

Regression tests: `tests/fulltext_limits_test.rs`,
`test_fulltext_search_huge_limit_and_skip`, `test_vector_search_huge_limit`.

### Fixed — Negated operators on array paths and `$elemMatch` sub-queries (mcp-server v1.0.560)

Audit 2026-10-07 O1, O2, O3, O7 (high: `delete_many` removed documents it
should have kept).

- **Root cause (O1):** for a path that traverses an array (`items.name`,
  `$**.name`) the matcher evaluated every operator with "any value matches".
  That is right for positive operators but inverts `$ne`, `$nin` and `$not`:
  `{"items.name": {"$ne": "a"}}` matched `[{name:"a"},{name:"b"}]` through the
  `"b"` element, so `delete_many` deleted it.
- **Root cause (O2/O3):** `$elemMatch` on sub-document elements only looked
  at `$`-keys of a field condition, so an object-valued condition
  (`{meta: {c: "red"}}`) matched every element; dotted paths, implicit array
  matching, `$or`/`$and`/`$nor` and nested `$not` did not work inside it.
- **Root cause (O7):** `$all` on an array path was checked per flattened value.
- **Fix:** `check_operator_match` (`query/operators/filter.rs`) requires every
  value to satisfy `$ne`/`$nin`/`$not` on multi-value paths, and evaluates
  `$all` as one equality per required value over the whole value set.
  `$elemMatch` follows MongoDB: a body made only of (non-logical) operators is
  a condition on each element value; otherwise each sub-document element is
  matched as a document with the normal matcher.
- Behaviour change (MongoDB-compatible): `{"tags": {"$all": ["a"]}}` now also
  matches a scalar `tags: "a"` (`$all` ⇔ `$and` of equalities).

Regression tests: `tests/array_path_negation_tests.rs` (find, count and
`delete_many`, with and without a multikey index).

### Fixed — Metadata rebuild recovers documents written through the API (mcp-server v1.0.559)

- **Symptom:** when both the metadata and the WAL were unreadable, the
  last-resort `rebuild_from_documents` scan recovered no collection at all
  for documents written through the normal API (insert/update); documents
  replayed from the WAL came back with an internal `_collection` field.
- **Root cause:** the scan attributes a record to a collection through its
  `_collection` field (`None => break`), but only WAL images and tombstones
  carried it — `write_document` stored the user document without it, so the
  scan stopped at the first document. WAL replay wrote the image (with
  `_collection`) as the stored document and reads returned it verbatim.
- **Fix:**
  - Every document record is stored with the collection mark as its first
    key (`{"_collection":"<name>",...}`, `mark_document_collection` in
    `write_document` / `write_document_full`, and in compaction, which
    re-serializes documents with sorted keys); `read_data` / `read_data_at`
    strip it by a byte-prefix check, so callers never see it. Compaction
    catch-up copies records with the raw readers.
  - The rebuild takes the latest readable metadata block as its base (each
    flush writes a full snapshot: catalog, indexes, schema) and applies only
    the records after it. A record without the mark (written before this
    change) is attributed through that base when exactly one collection
    knows its `_id`; otherwise it is counted, logged and skipped instead of
    stopping the scan. `live_document_count` no longer counts every version
    of an updated document, and `last_id` never drops below the base's.
- **Compatibility:** `_collection` is now a reserved top-level field (an
  existing value is replaced by the mark). Old files are read unchanged
  (unmarked records are returned as-is). Each stored document grows by
  `len(name) + 17` bytes.

Regression tests (`database::metadata_rebuild_tests`):
`rebuild_recovers_documents_written_through_the_api`,
`rebuild_after_compaction`, `compaction_keeps_collection_mark_first`,
`unmarked_record_attributed_through_earlier_metadata_block`,
`replayed_documents_have_no_collection_field`; `storage::io` unit tests for
the mark helpers.

### Fixed — Batch mode: updates and deletes no longer buffered out of order (mcp-server v1.0.558)

Audit 2026-10-06 #9, #18, #20 (high).

- **Root cause:** in Batch mode, `update_one`, `delete_one`, `update_many` and
  `delete_many` were prepared against storage, which does not contain the
  earlier operations still in the batch buffer, and `flush_batch` then persisted
  the buffer grouped by type (inserts, updates, deletes, update_many,
  delete_many) instead of in WAL order.
  - **#9:** the WAL `Update` image came from the stale prepare snapshot while
    persist re-applied the operators, so crash replay before the next
    checkpoint lost increments/fields or resurrected a deleted document.
  - **#18:** `update_many` wrote back its prepare-time snapshot: a buffered
    delete came back and an earlier buffered `$inc` was lost
    (`count_documents` and `find` disagreed).
  - **#20:** the buffered `update_one` skipped the unique check; the flush
    failed after removing the document from its indexes while the caller had
    already got `Ok`.
- **Fix:** Batch mode buffers inserts only. An update or delete first flushes
  the pending batch (`flush_pending_batch`) and then runs through the Safe path
  (validation and unique checks before any change, WAL commit, persist). The
  now-unused batch update/delete plumbing (`*_prepare_batch`,
  `*_persist_batch`, `UpdateOnePreparedBatch`, `DeleteOnePreparedBatch`, the
  `BatchDocBuffer` update/delete/_many queues) is removed.
- Trade-off: Batch-mode updates and deletes are no longer batched (one WAL
  fsync each); inserts keep the batched throughput. README, CLAUDE.md and the
  `DurabilityMode::Batch` doc updated.

Regression tests: `crash_replay_matches_acknowledged_updates`,
`update_many_sees_earlier_writes`,
`unique_violation_reported_by_update_and_index_intact`.

### Fixed — WAL cleared while index changes existed only in memory (mcp-server v1.0.557)

- **A write between a checkpoint's index flush and its WAL clear lost its index
  entries on the next crash.** The index flush runs without the persist gate (so
  inserts are not blocked for minutes); the gate is taken only for the metadata
  flush + WAL clear, which then cleared the *whole* WAL. A write in that window
  had its index change only in memory, and after a crash the indexed query
  missed the document. The MCP server's periodic checkpoint (index flush and
  `checkpoint_wal_only` as two calls) has the same window. The WAL clear now
  keeps the entries of transactions after the watermark the index flush stamped
  (`WriteAheadLog::retain_after`, `StorageEngine::checkpoint_keeping_wal_after`,
  `DatabaseCore::index_flush_watermark`); index replay at reopen applies only
  `tx_id > last_flushed_tx_id`, and storage replay is idempotent.
- **Crash recovery cleared the WAL although index replay is lazy.** Indexes are
  replayed from the recovered operations when a collection is first opened, but
  the WAL was cleared at open. A second crash lost those index changes, and a
  collection not opened before a clean close kept stale index files that the
  clean-shutdown flag then trusted. Recovery now keeps the committed
  transactions (aborted/torn ones are dropped), and open replays the indexes of
  every collection with recovered operations immediately; the next checkpoint
  drops the entries.
- `StorageEngine::checkpoint_wal_clear_only` / `checkpoint_with_preserialized`
  take a `keep_after: Option<TransactionId>` (only called from
  `DatabaseCore::checkpoint_wal_only`).

Regression tests: `write_between_index_flush_and_wal_clear_survives_crash`,
`recovered_index_changes_survive_clean_close_without_access`,
`recovered_index_changes_survive_second_crash`,
`retain_after_keeps_later_transactions`.

### Fixed — hot backup now includes the WAL (backup format v2) (mcp-server v1.0.556)

Audit 2026-10-06 #32 (high).

- **A hot backup silently lost every write since the last checkpoint.** The
  on-disk header and catalog are updated only at checkpoint; later inserts,
  updates and deletes are reachable only through the `.wal`, which the backup
  never copied. A restored database came back up to one checkpoint interval
  old (deleted documents back, recent inserts gone) while the backup reported
  success.
- The backup now stores the WAL that belongs to its header snapshot in a WAL
  section after the payload (flag bit 1; part 1 of a split backup), covered by
  the content hash. The snapshot and WAL are taken as a consistent pair: if a
  checkpoint or compaction changes the header while the WAL is read, the
  capture is retried (`BackupError::SnapshotUnstable` after 5 attempts).
- Restore writes the target backup's WAL next to the restored file (and
  removes any other WAL there); the first open replays it.
- **Backup format version 2.** A v1 tool would ignore the WAL section, so it
  now refuses v2 files (`UnsupportedVersion`); this version reads v1 and v2.
  Payload readers use the header's `compressed_length` instead of "everything
  up to the footer". `ironbase-backup info` shows whether a WAL is included.

Regression tests (`ironbase-backup/tests/audit_tests.rs`):
`hot_backup_includes_writes_since_checkpoint` (full + WAL-only incremental),
`multipart_hot_backup_restores_wal`, `restore_removes_foreign_wal_at_target`;
`format::tests::test_wal_flag_and_v1_compat`.

### Fixed — rejected raw update corrupting indexes, upsert `$each`, case-insensitive distinct/`$group` (mcp-server v1.0.555)

Audit 2026-10-06 #35-#37 (medium).

- **#35 — `update_one_raw` validated the schema after changing the indexes and
  writing a tombstone.** A schema-rejected update (Unsafe mode, and every
  `MemoryStorage` update) left the indexes holding the new value while storage
  kept the old document, so indexed queries no longer found it. Both the `_id`
  fast path and the scan path now validate before any change, like the other
  update paths.
- **#36 — upsert-insert stored `$push`/`$addToSet` modifiers literally**
  (`tags: [{"$each": [...]}]`). The upsert document builder now uses the same
  `$each`/`$position`/`$slice` handling as an update of an existing document
  (shared `push_with_modifiers` / `parse_each_modifier`).
- **#37 — `distinct` answered from a case-insensitive index,** returning
  lowercased values and merging spellings that differ only in case. The
  count-only `$group` index optimization had the same bug. Both now skip
  case-insensitive indexes and fall back to the document scan.

Regression tests: `schema_rejected_update_keeps_index`,
`upsert_insert_applies_each_modifier`,
`case_insensitive_index_not_used_for_distinct_or_group`.

### Fixed — WAL recovery: clear only after the replay is durable, stale aborted groups (mcp-server v1.0.554)

Audit 2026-10-06 #33, #34 (medium), #41 (low).

- **#33 — recovery truncated the WAL before the replayed state was durable.**
  `recover_from_wal` cleared the WAL right after replaying into unsynced
  storage; the metadata that makes the replayed documents reachable was
  written only later by the caller. A failure or crash in that window lost the
  committed transactions for good. `recover_from_wal` now runs
  `flush_metadata()` (fsynced) before `wal.clear()`; replay is idempotent, so
  a WAL that survives is simply replayed again. Replay also no longer calls
  `create_collection` (which flushed and cleared the WAL mid-replay) for a
  collection missing from the metadata.
- **#34 — a WAL with no committed transaction was never cleared.** Its aborted
  or torn groups stayed, and after a crash the tx-id watermark can restart
  below their ids, so a reused id merged them into a new transaction. Recovery
  now clears such a WAL, and `WriteAheadLog::recover` starts a fresh group on
  every BEGIN.
- **ABORT after COMMIT was ignored since the commit-order replay (#7).** A
  transaction is now emitted at its COMMIT, so the ABORT written by
  `abort_committed_transaction` after a failed persist could no longer retract
  it, and a write the caller saw fail was replayed. `recover` now removes the
  already emitted transaction in that case.
- **Opening a database deleted other databases' in-flight index temp files.**
  The orphan cleanup in `StorageEngine::open` removed every `*.idx.tmp`,
  `*.fzidx.tmp` and `*.ftidx.tmp` in the directory. Since B+ tree saves go
  through a temp file (#22), another open database's index save in the same
  directory could fail with `NotFound` on the rename (seen as intermittent
  `create_index` failures in `collection_core_tests`). Only files with this
  database's `{stem}_` prefix are removed now; `.hnsw.tmp` (no database
  prefix in its name) is still swept directory-wide.
- **#41 — `read_exact_at` ignored the byte count of `pread`/`seek_read`,** so a
  short read returned a zero-padded document. It now fills the whole buffer or
  fails with `UnexpectedEof`.

Regression tests: `replayed_state_is_durable_before_wal_is_cleared`,
`aborted_commit_not_resurrected_after_tx_id_reuse`,
`commit_then_abort_is_not_recovered`, `torn_group_does_not_merge_into_reused_id`,
`truncated_document_is_an_error`, `orphan_cleanup_keeps_other_databases_temp_files`.

### Fixed — hot backup: incremental after compaction, torn snapshot, unverified parts (mcp-server v1.0.553)

Audit 2026-10-06 #31, #38-#40 (high/medium/low).

- **#31 — an incremental backup after compaction stitched two file layouts
  together.** The only lineage check was "the file did not shrink", so once a
  compacted file grew past the previous backup, the incremental appended the
  new layout's tail and header to the old layout's prefix; restore and verify
  still reported success. `create_backup` now compares the DB header's
  `last_compact_size` with the previous backup's and fails with
  `BackupError::LayoutChanged` (take a `--full` backup).
- **#38 — file size, `data_end_offset` and the DB header were read at different
  times.** A checkpoint in between left bytes out of every backup or produced a
  header pointing past the copied data (and could underflow
  `db_size - start_offset`). The backup now reads the header once and copies
  exactly up to that header's `data_end_offset` through one file handle; a
  `data_end_offset` behind the previous backup is reported as `DatabaseShrunk`.
- **#39 — verify and restore never checked parts 2..N of a multi-part backup.**
  `verify_backup` now checks each later part's part number, part count and
  content hash.
- **#40 — restoring an empty incremental wrote the DB header at
  `data_end_offset` instead of offset 0.** Both restore paths now treat a
  payload of exactly the header size as header-only.

Not fixed here: #32 (hot backup does not include the WAL) needs a design
decision.

Regression tests (`ironbase-backup/tests/audit_tests.rs`):
`incremental_after_compaction_is_rejected`,
`full_and_incremental_restore_consistent_database`,
`corrupt_later_part_fails_verification`.

### Fixed — index state across crash, drop/rename and failed shutdown (mcp-server v1.0.552)

Audit 2026-10-06 #27-#30 (high).

- **#27 — the `_id` index was never WAL-replayed on a dirty reopen.** It was
  loaded from its last-checkpoint `.idx` but, not being in `meta.indexes`,
  skipped by the B+ tree replay, so it missed every post-checkpoint insert. It
  is now replayed from the recovered operations like the user indexes.
- **#28 — `drop_collection`, `force_drop_collection`, `rename_collection`,
  `set_collection_flags` (and `create_system_collection`) and `flush` cleared
  the whole WAL without persisting dirty indexes**, so other collections' index
  changes were lost on the next crash. They now flush every dirty index first
  (`flush_all_index_managers`) while holding the persist gate exclusively.
- **#29 — `rename_collection` dropped the in-memory indexes without flushing**
  and then trusted the moved files. Covered by the same flush.
- **#30 — a shutdown whose index flush failed was still marked clean**, and the
  WAL was cleared, so the next open trusted stale index files. `close()` and
  `Drop` now call `Storage::abandon_shutdown()` in that case: the storage's Drop
  keeps the WAL and the dirty flag, and the next open recovers as after a crash.

Regression tests: `id_index_replayed_after_crash`,
`drop_collection_persists_other_indexes`,
`rename_collection_keeps_unflushed_index_changes`,
`failed_index_flush_on_close_keeps_wal_for_recovery`.

### Fixed — index maintenance: ghost B+ tree entries, lazy index destroyed on checkpoint, fulltext and vector index corruption (mcp-server v1.0.551)

Audit 2026-10-06 #21-#26 (high).

- **#21 — B+ tree delete missed duplicate keys left of a separator.** Leaves
  split by position keep equal keys on both sides, but delete only followed the
  right child, so ghost entries piled up and `count_documents` on low-cardinality
  indexed fields was wrong. Delete now tries every child that can hold the key.
- **#22 — checkpointing a lazy-mode B+ tree destroyed it.** The index file was
  truncated before the lazy tree read its unloaded nodes from it, and unloaded
  children were saved as offsets into the old file. `save_to_file` now loads the
  tree first, `persist_index_to_disk` writes a temp file and renames it, and
  `batch_update_indexes` only marks an index dirty when a key really changed.
- **#23 — the two-phase fulltext flush dropped the per-document token records.**
  Their offsets then pointed into the new file's tables, so updates and deletes
  of every document indexed before the first checkpoint failed silently. The
  records are now copied into the new file and their offsets remapped.
- **#24 — vector index node ids differed between paths.** Create/rebuild/search
  used prefixed ids (`s:x`), live insert/update/delete unprefixed ones (`x`), so
  updates duplicated documents, deletes left them searchable, and filtered
  search missed live inserts. All paths now use the prefixed id; removals also
  drop the legacy unprefixed node.
- **#25 — fulltext update in lazy mode kept the old text's postings.** `insert`
  cleared the deletion marker, so disk postings of tokens only in the old text
  came back (and were persisted). The marker now only hides frozen/disk
  postings and stays until a flush drops them.
- **#26 — HNSW search returned orphan nodes of re-inserted ids.** A node is now
  active only if its id maps to that very node.

Regression tests: `delete_finds_duplicate_keys_left_of_separator`,
`saving_lazy_tree_keeps_all_entries`,
`fulltext_updates_after_checkpoint_replace_old_postings`,
`vector_index_live_updates_match_created_nodes`,
`reinserted_id_returns_only_the_new_vector`.

### Fixed — CRUD writes: duplicate _id overwrote documents, phantom index entries, mutable _id, lost update_many updates (mcp-server v1.0.550)

Audit 2026-10-06 #15, #16, #17, #19 (high).

- **#15 — inserting a duplicate `_id` replaced the existing document.** The
  prepare check skips the `_id` index, and the Safe insert path writes storage
  before the `_id` index would reject it, so the original was overwritten and
  the caller still got `Duplicate key`. `insert_one`/`insert_many` now reject an
  `_id` that is live in the catalog (or repeated within the batch) before the
  WAL commit, and `insert_one_persist` re-checks under the storage lock.
- **#16 — a failed `insert_many` left phantom index entries.**
  `batch_add_to_indexes` stopped at the first duplicate and kept the entries of
  the documents before it (which were never stored), so later inserts of those
  keys failed. It now rolls back everything the batch added.
- **#17 — `$set`/`$unset` on `_id` corrupted document identity.** `_id` is now
  immutable like in MongoDB; `$set` to the current value stays allowed.
- **#19 — concurrent writers lost `update_many` updates.** `update_many` read
  its documents and wrote them back under separate lock acquisitions, so a
  concurrent update was overwritten and a concurrent delete resurrected.
  `update_one`, `delete_one` (Safe/Unsafe), `update_many` and `delete_many` now
  hold the per-collection write lock, taken after the auto-write guard like
  `insert_one`.

Batch-mode findings #18 and #20 are left for the Batch mode rework (with #9).

Regression tests: `duplicate_id_insert_keeps_original`,
`failed_insert_many_leaves_no_phantom_index_entries`,
`update_cannot_change_id`,
`concurrent_update_many_and_update_one_keep_all_updates`.

### Fixed — explicit transactions: stale indexes, own writes invisible, unique keys, lost updates (mcp-server v1.0.549)

Audit 2026-10-06 #11-#14 (high).

- **#11 — commit never updated the indexes.** Committed transactions wrote
  their documents but left every in-memory index unchanged, so indexed queries
  missed committed data, also after a clean restart (the stale index was
  flushed). Commit now applies the operations to all index types through the
  same add/remove path as auto-commit writes, while the write lock is held.
- **#12 — a transaction did not see its own writes.** `update_one_tx` and
  `delete_one_tx` read committed storage only: a second delete of the same
  document corrupted the live count, delete-then-update resurrected the
  document, repeated `$inc` lost increments. They now look the target up in
  committed storage overlaid with the transaction's buffered operations.
- **#13 — `insert_one_tx` skipped the unique-index check.** It now runs the
  same `check_index_constraints` as the auto-commit insert.
- **#14 — auto-commit writes could be overwritten by a transaction.**
  Auto-commits only waited for the transaction lock to be free and then
  wrote without holding it, so a transaction could snapshot a document in the
  middle of an auto-commit and later write the stale copy back. The lock is
  now shared/exclusive: auto-commit writes hold it shared for the whole
  read-modify-write, a transaction holds it exclusively from its first write
  to commit/rollback, and a waiting transaction blocks new auto-commits so it
  cannot be starved.

Regression tests: `commit_updates_indexes`, `transaction_reads_its_own_writes`,
`insert_one_tx_rejects_duplicate_unique_key`,
`auto_commit_and_transaction_updates_do_not_get_lost`.

### Fixed — WAL: random replay order, checkpoint dropping acknowledged writes, index watermark (mcp-server v1.0.548)

Audit 2026-10-06 #7, #8, #10 (high).

- **#7 — crash recovery replayed transactions in random order.**
  `WriteAheadLog::recover` grouped entries in a `HashMap` and returned them by
  iterating it. Replay writes full document images, so after a crash deleted
  documents came back and updates were lost, differently on every run. A
  transaction is now emitted when its COMMIT is read (log order).
- **#8 — a checkpoint could clear an acknowledged write from the WAL.** A
  Safe-mode auto-commit writes the WAL and the storage under two separate
  lock acquisitions. A checkpoint in between flushed metadata without the
  document and cleared the WAL, so a crash before the next checkpoint lost the
  write. Auto-commits now hold a shared `persist_gate` from the WAL commit
  until the storage write is done; every WAL-clearing path (`checkpoint`,
  `checkpoint_wal_only`, `flush`, `set_collection_flags`) takes it exclusively.
- **#10 — the index watermark could pass a write that was not indexed yet.**
  `max_committed_tx_id` moves at the WAL commit, before the document reaches
  the indexes, and ids are assigned before commit order is known. An index
  flush in between was stamped past the write, so crash recovery never
  replayed it into the index. Auto-transactions are now registered in an
  in-flight set from id allocation until they are persisted and indexed, and
  `watermark_tx_id()` stays below the oldest of them.

Not fixed here: audit #9 (Batch mode WAL images taken from a stale snapshot) is
deferred, and a checkpoint still clears the whole WAL after its index flush, so
a write indexed between the two is only in the in-memory index until the next
flush (same class as audit #28).

Regression tests: `crash_recovery_replays_in_commit_order`,
`checkpoint_waits_for_committed_but_unpersisted_write`,
`index_watermark_stays_below_unindexed_write`.

### Fixed — compaction: double-counted updates, scans dropping documents, concurrent compact() corrupting the file (mcp-server v1.0.547)

Audit 2026-10-06 #4, #5, #6 (high).

- **#4 — `count_documents({})` inflated after compaction.** For a document
  updated during Phase B, Phase C removed its catalog entry before writing the
  new version, so `write_doc_to_temp` counted it as new: `document_count` and
  `live_document_count` grew by one per updated document and were persisted.
  The catalog entry is now just repointed.
- **#5 — collection scans silently dropped documents during a compaction.**
  `scan_documents_with_early_termination` snapshots catalog offsets, releases
  the lock and reads each document under a fresh short lock. After a
  compaction swap the old offsets point into the new file, and the scan
  skipped the unreadable entries without an error. `StorageEngine` now keeps a
  `layout_generation` (bumped on every swap, exposed through
  `RawStorage::layout_generation`); when it changed, the scan looks the offset
  up again by `_id`.
- **#6 — `compact()` during `compact_nonblocking()` corrupted the live file.**
  The blocking `compact()` did not check the `is_compacting` guard, truncated
  the shared `<db>.compact` temp file under the running Phase B, and the
  Phase-B file handle then wrote into the live database. Both entry points now
  take the same RAII guard (also released on panic); the second caller gets
  `OperationNotAllowed`.
- The compacted metadata writer now uses the same checked `u32` length prefix
  as the regular metadata writer instead of a silent truncating cast.

Regression tests: `compact_nonblocking_counts_phase_b_updates_once`,
`collection_scan_concurrent_with_compaction_returns_all_documents`,
`blocking_compact_rejected_during_nonblocking_compaction`.

### Fixed — non-blocking compaction reverted collection metadata, later inserts overwrote documents (mcp-server v1.0.546)

Audit 2026-10-06 #2 (critical). Phase B of `compact_nonblocking` (the MCP
auto-compact path) runs without the storage lock and builds the new metadata
from a clone of the Phase-A snapshot. Phase C reconciled only the document
catalog and order, so every other per-collection field reverted on the swap:

- `last_id` went back to its snapshot value, so the next auto-id inserts reused
  the ids of documents inserted during Phase B and overwrote them (the original
  documents were lost even though the insert returned a duplicate-key error);
- indexes, fuzzy/fulltext/vector index definitions, schema, flags and the
  auto-embedding config created or changed during Phase B disappeared from the
  persisted metadata.

Phase C now takes all non-layout fields from the current metadata. The copy
destructures `CollectionMeta` exhaustively, so a future field cannot be missed
silently. Regression test: `compact_nonblocking_keeps_phase_b_metadata`.

### Fixed — metadata recovery could silently wipe the whole database (mcp-server v1.0.545)

Two storage bugs that, together, made `open()` return `Ok` with **zero
collections** and persist that empty state (found by the 2026-10-06 correctness
audit, #1 and #3):

- **>64 MB collection metadata was unreadable.** The writer serialized each
  `CollectionMeta` with no size limit, but the reader rejected any length above
  `MAX_METADATA_SIZE` (64 MB) as `Corruption` — reached at roughly 1.6M int ids
  or a few hundred thousand long string ids. `open()` treated that as
  recoverable corruption and fell back to the document-scan rebuild below.
  The reader now bounds each length by the bytes actually left in the file
  (same DoS protection, no artificial cap; allocation via `try_reserve_exact`),
  and the writer refuses a length that would overflow the `u32` prefix instead
  of silently truncating it.
- **`rebuild_from_documents()` destroyed live data.** Every flush appends a
  metadata block at `data_end_offset` and later documents follow it, so blocks
  are interleaved with documents. The scan stopped at the first non-document
  record — the metadata block at offset 256 — recovered nothing, and wrote the
  new (empty) metadata *at the scan stop offset*, i.e. over live documents.
  The scan now steps over complete metadata blocks (`metadata_block_end`,
  streaming JSON validation, no full load) and the recovered metadata is always
  appended at EOF, so a scan that stops early can no longer overwrite data.
  The scan also steps over legacy v1 `[len][CollectionMeta]` entries (no count
  prefix) that sit between the header and the documents.
- Collection metadata entries are parsed as a stream from the file instead of
  being buffered whole, so a corrupted length that still fits in a large file
  cannot force a multi-GB allocation during `open()`.

Regression tests: `test_load_metadata_larger_than_max_metadata_size`,
`test_rebuild_from_documents_skips_interleaved_metadata`,
`test_rebuild_from_documents_skips_legacy_v1_metadata`.

### Removed — auto-compaction host-memory RAM gate (mcp-server v1.0.544)

Removes the `max_file_to_ram_ratio` gate (Fix A of the #111 host-memory-safe
compaction work) that skipped auto-compaction when the data file exceeded a
fraction (default 0.5) of available RAM. That gate was a wrong call: the freeze it
guarded against (2026-06-16, a 7.1GB legacy file froze an 11GB WSL2 host) was a
page-cache-management bug, fixed *structurally* by the page-cache-bounded compaction
I/O (`storage/io.rs`: `posix_fadvise(DONTNEED)` + `sync_file_range`, #111 PR-2 / #114),
which bounds the resident footprint to ~`chunk_size` regardless of file size. A RAM
gate layered on top only *disabled* auto-compaction for large files that are now safe
to compact — a capability regression (large bloated files would never auto-reclaim).
Manual `db_compact` was never gated, so large files always compacted manually.

`should_compact` is back to its three gates (bloat ratio, min file size, cooldown);
`exceeds_memory_safety`, the `max_file_to_ram_ratio` config field, and the
`available_ram`/`blocked_by_memory` plumbing in `auto_compact_check` are gone. The
legacy baseline seed (Fix C) and the page-cache-bounded I/O (Fix B) stay — those are
the actual fixes. Config note: `[compaction] max_file_to_ram_ratio` is no longer
read; legacy configs that set it are ignored (serde tolerates the unknown key).

### Added — context_fields: document-identity contextual embedding (mcp-server v1.0.543)

Per-collection document-identity breadcrumb prepended to each chunk's *embedding*
text (the stored chunk text is unchanged — embed-text ≠ store-text, the existing
contextual-embedding pattern). The breadcrumb is built from declared metadata
fields, e.g. `"customer: Agrovario Kft. | title: …"`, so the identical boilerplate
chunks of different documents get *distinct* vectors instead of colliding.

- New `context_fields` parameter on `rag_collection_create` (persisted into the RAG
  config) and `rag_document_import` (explicit value wins, else falls back to the
  stored RAG config). Order: context → section breadcrumb → cleaned body.
- Backward compatible: `RagConfig.context_fields` uses `#[serde(default)]`, so legacy
  configs deserialize to an empty list → verbatim embedding (no behavior change).
- Only the `rag_document_import` path honors `context_fields`; `embed_document` and
  the Rhai `db_rag_import` stay verbatim by design (documented boundary, like the
  generic auto-embed verbatim convention).
- Eval-harness A/B (rdocs): nDCG@10 +25%, Recall@10 +13%.

### Fixed — deterministic HNSW rebuild order (flaky self-retrieval) (core v0.3.346, mcp v1.0.542)

`HnswIndex::rebuild()` re-inserted the active vectors in `id_to_index` (a `HashMap`)
iteration order, which Rust randomizes per process. HNSW graph construction is
insertion-order dependent, so every rebuild produced a *different* graph → recall
became non-deterministic. This surfaced as a flaky test,
`forced_compact_rebuilds_and_clears_orphans`: its post-rebuild `assert_top1`
self-retrieval missed ~10% of the time on Linux (and intermittently on macOS CI). The
miss is a reachability artifact (the self vector has cosine 1.0, strictly maximal — it
fails to be *reached*, not mis-ranked), so it could not be fixed by widening
`ef_search` (verified: still ~2% at ef=16×N).

Root cause fix: re-insert in a deterministic order (sorted by current node index, which
reconstructs the original insertion order). The per-index level RNG is already
deterministically seeded, so a stable insert order makes the whole rebuild reproducible
— and every rebuild caller (forced `db_compact`, checkpoint orphan rebuild) now produces
a stable graph. No quality regression: the brute-force recall@10 gates
(`recall_at10_vs_bruteforce_*`, `hnsw_recall_meets_target`) stay green; the previously
flaky test now passes 100/100 locally. Behavior-only change, no API/format change.

### Fixed — compaction source page-cache drop: final-chunk source tail (K-1) (core v0.3.345, mcp v1.0.541)

Follow-up to the page-cache-bounded compaction I/O (v1.0.539–540), from a multi-agent
review (K-1, three independent agents). The in-loop source `posix_fadvise(DONTNEED)` in
`compact_scan_standalone` deliberately stops at the in-progress document's start (`offset`,
exclusive), so the LAST chunk's source pages are never reached by it — the final-flush branch
only evicted the *target* (`temp_file`) range, leaving the source tail
`[src_dropped_upto, snapshot_data_end_offset)` resident in the page cache until the read
handle is dropped. On a large file that tail can be a full chunk, partly defeating the
~`chunk_size` footprint goal for the final chunk. After the final flush every document has
been read and written, so the whole remaining source prefix up to the read boundary is now
dropped (guarded `if snapshot_data_end_offset > src_dropped_upto`, mirroring the in-loop
delta). Advisory only — data round-trip unchanged; full core compaction suite (14 integration
tests, incl. the multi-chunk guard) stays green.

### Fixed — compaction source page-cache drop: delta instead of cumulative prefix (core v0.3.344, mcp v1.0.540)

Follow-up to the PR-2 page-cache-bounded compaction I/O (v1.0.539), from a multi-agent
review. The source-side `posix_fadvise(DONTNEED)` in `compact_scan_standalone` dropped
`[0, offset)` on every chunk flush — re-walking the whole already-evicted prefix each time
(cumulative O(chunks · file_size) kernel work) and, because the snapshot collection map is a
`HashMap` (non-deterministic order), `offset` is not globally monotonic across collections,
so the "consumed prefix" framing was wrong for multi-collection databases. Now a monotonic
high-water mark (`src_dropped_upto`) drops only the new delta `[src_dropped_upto, offset)`
once: O(file_size) total, robust to collection order, never re-dropping or evicting the
in-progress document's pages. Advisory only — data round-trip unchanged; the full core
compaction suite (14 integration tests, incl. the multi-chunk guard) stays green.

Also: documented the `[compaction]` section in `mcp-server/config.example.toml` (the
tracked operator template; the live `config.toml` is gitignored) — including the
host-memory-safety `max_file_to_ram_ratio` gate, previously only discoverable from source.

### Fixed — PR-2: page-cache-bounded compaction I/O (Fix B) (mcp-server v1.0.539, core v0.3.343)

Completes the host-memory-safe compaction work (PR-1 was the legacy baseline seed + RAM-aware
auto-compact gate below). A full-file compaction reads the entire source and writes the entire
target through buffered I/O, so the OS page cache balloons to ~file size and can freeze a
small-RAM host (the page cache is reclaimable → a cgroup `MemoryMax` does not protect against it).

`compact_scan_standalone` now keeps the resident page-cache footprint bounded to ~`chunk_size`
regardless of total file size, via Linux page-cache hints (`storage/io.rs`, `#[cfg(target_os =
"linux")]`; macOS/Windows get no-op fallbacks — `posix_fadvise`/`sync_file_range` are unavailable
there and the freeze was verified on Linux/WSL2):
- `advise_sequential` on the source fd at start (keeps readahead effective);
- after each chunk flush, `flush_range_to_disk` (`sync_file_range` WAIT_BEFORE|WRITE|WAIT_AFTER) +
  `advise_dontneed(POSIX_FADV_DONTNEED)` on the just-written target range, so dirty pages are
  written back and dropped instead of accumulating;
- `advise_dontneed` on the consumed source region up to the current read offset (readahead ahead
  of it is preserved).

All hints are advisory and best-effort (errors ignored); they never change the bytes written —
data round-trip is unaffected. With this, a `db_compact` (manual or automatic) of a 100GB file
stays bounded instead of freezing the host. Guard:
`compaction_many_chunks_preserves_all_data` (2500 docs > default chunk_size → multiple
flush→sync→DONTNEED cycles, verifies every live doc survives and tombstones are dropped); full
core compaction suite (14 integration tests) green.

### Changed — BREAKING: lexical retrieval default is now disjunctive (OR), industry-standard (mcp-server v1.0.537)

The fulltext / hybrid-fusion lexical lane now defaults to **disjunctive (OR)** matching
instead of conjunctive (AND). This aligns IronBase with the industry-standard hybrid /
RRF design: the lexical lane retrieves disjunctively and relevance is decided by the
graded BM25 score + RRF + reranking — not by a binary all-terms gate applied *before*
fusion.

**Why.** The prior AND default (v1.0.389–536) ran a document-level AND qualification that
HARD-FILTERED the fulltext lane to documents containing every query token. This dropped
strong partial matches — a BM25 rank-1 hit could vanish entirely from the fused result
when the document lacked any single query token (e.g. a synonym: query "légkondi", doc
"klíma"). Re-binarizing BM25's inherently graded scoring is non-standard for RRF, where
each retriever is meant to run independently and cover the other's blind spot. Measured on
the rdocs eval set, switching to OR lifts specific-query Recall@10 from 0.625 → 0.782
(and Recall@5 0.537 → 0.671) at a small precision cost on high-redundancy browse queries.

A separate fuzzy-coverage membership multiplier was prototyped and **rejected**: a real
server-side A/B showed it is byte-for-byte identical to plain OR once reranking is on
(the existing rerank density boost already supplies the graded coverage signal), and the
literature confirms the classic Fuzzy IR model is a pre-BM25 Boolean-era technique that
modern BM25+RRF hybrids do not layer on.

**Migration.** `mode="and"` is still available as an explicit opt-in precision filter
(all query tokens required), and `match_scope` ("document"/"chunk") continues to apply
**only** under `mode="and"`. Clients that relied on the implicit AND default must now pass
`mode="and"` to preserve the old behavior. Affects `fulltext_search`, the Rhai
`db_hybrid_search`, and the `search` tool's internal fusion (single decision point:
`fusion::resolve_and_mode`).
### Fixed — host-memory-safe auto-compaction: legacy baseline seed + RAM-aware gate (mcp-server v1.0.538 / core v0.3.342 — folded into the v1.0.539 / v0.3.343 build below; no separate tag)

Auto-compaction could freeze the host. Two independent root causes, two layered fixes (PR-1 of the
plan in `~/.claude/plans/compaction-host-memory-safe.md`).

**Fix C — legacy / never-compacted baseline seed (`database/mod.rs` open path).** A file written
before P1-7 (Header < v6), or *any* DB that has never been compacted, persists
`last_compact_size = 0`. With 0, `storage_wastage()` computes `bloat_ratio = +inf`, so
`should_compact()` fires a full-file compaction ~5 min (`check_interval_secs = 300`) after **every**
startup. On a large file the buffered whole-file read+write balloons the OS page cache and freezes
the host — verified 2026-06-16: a 7.1GB legacy `docs.mlite` froze an 11GB WSL2 host three times (the
page cache is reclaimable, so a cgroup `MemoryMax` does *not* protect against it). The open path now
seeds the in-memory baseline from the current file size when live data is present, so bloat starts at
~1.0 instead of `+inf`; it self-corrects at the first real compaction and is persisted on graceful
close. An empty / all-tombstone file is **not** seeded (stays 0 → genuine garbage remains eligible
for reclaim). The estimate is logged (`tracing::warn!`), never silent. Guards:
`never_compacted_db_with_data_seeds_finite_bloat_on_open`, `empty_db_does_not_seed_baseline_on_open`.

**Fix A — RAM-aware auto-compact gate (`compaction.rs`).** New 4th gate in `should_compact`: skip
auto-compaction when the data file exceeds `max_file_to_ram_ratio` (default `0.5`) of available
system RAM, since a full compaction's transient page-cache footprint is ~file_size. A 100GB file on
a 16GB host now never auto-compacts blindly; the operator can still run a manual `db_compact` in a
maintenance window or on a larger host. `0.0` disables the gate. The warn fires only when bloat +
min-size gates would otherwise have passed (a compaction was genuinely wanted but refused). New
config: `[compaction] max_file_to_ram_ratio` (serde default, legacy configs unaffected). Guards: 7
unit tests in `compaction::tests` (incl. `should_compact_refuses_oversized_file_even_at_infinite_bloat`
reproducing the verified WSL case).

PR-2 (Fix B — page-cache-bounded compaction I/O) is now also done: see the entry above
(`posix_fadvise(DONTNEED)` + `sync_file_range`, `#[cfg(target_os = "linux")]`), so a manual
compaction of a 100GB file stays bounded regardless of file size.

### Fixed — index-based $group count path: multiplier overflow + stale planner references (mcp-server v1.0.535, core v0.3.341)

Post-review follow-up on this branch (fresh `/code-review` pass over the full diff).

**Index-based `$group` count overflow.** The v1.0.533 fix made the CountOnly fast path saturate
`(count as i64).saturating_mul(multiplier)` to match the streaming accumulator — but the **third**
path with the same `$sum: <constant>` semantics, the index-based `$group` execution
(`group_stage.rs` `try_index_based_execute_with_context` and the legacy `try_index_based_execute`),
still used plain `n * count`: debug panic / silent release wrap on
`[{$group: {_id: "$city", t: {$sum: i64::MAX}}}]` over an indexed field. Both sites now use
`saturating_mul`; regression test `test_index_based_group_count_saturates_multiplier_overflow`.

**Stale references to the removed planner.** `docs/AGGREGATION_OPTIMIZER_PLAN.md` got a status note
(Phase 2 cost model implemented, found dead, removed in this branch — do not re-implement);
the `(but may use CountByField ...)` comment in `aggregation_context_tests.rs` and the
`LOGICAL PLAN TYPES` banner in `optimizer.rs` no longer name deleted machinery. Re-added the
unit-level guard deleted with the planner tests: `test_no_count_only_with_field_id` pins that a
field-`_id` count never takes the CountOnly fast path (`id_kind` guard).

### BREAKING / Fixed — $count empty-input MongoDB compat + dead aggregation-planner code removed (mcp-server v1.0.534, core v0.3.340)

Follow-up to the aggregate-planner review (findings #3–#5).

**#3 — BREAKING: `$count` over empty input now returns `[]` (MongoDB semantics).**
*Migration:* clients that indexed the result unconditionally (`results[0].n` — including saved Rhai
scripts using `db_aggregate`) must handle an empty result set when the `$match` filters everything
out; previously they received `[{<field>: 0}]`. `$count` is sugar for
`{$group:{_id:null,n:{$sum:1}}},{$project:{_id:0}}`, and a `_id: null` $group emits nothing for zero
input rows — IronBase's streaming `$group` path already returned `[]`, but the `$count` stage returned
`[{<field>: 0}]`, an internal inconsistency. Fixed across **all four** materialization sites so they
agree: `CountStage::execute` (Vec path), both streaming `$count` branches in `pipeline.rs`
(`execute_streaming_with_limits`, `execute_with_context`), and the count-only fast path in
`collection_core/aggregate.rs` (the `include_id && count == 0` guard became `count == 0`, since the
`$count` form now also returns `[]`). New tests cover each path
(`test_count_stage_empty_input`, `test_count_stage_empty_fastpath_returns_no_doc`,
`test_count_stage_empty_streaming_returns_no_doc`, `test_count_after_empty_group_returns_no_doc`); the
`prop_aggregate_match_count_matches_count_documents` property test (which already tolerated empty
results) still passes.

**#4/#5/#6 — removed dead aggregation-planner code (`aggregation/optimizer.rs`).** The entire unused
"Phase 2" cost model (`LogicalPlan`, `PhysicalPlan`, `select_plan`, `CollectionStats`, `CostEstimate`)
had no live consumer — only its own unit tests. Likewise the `CountByField` fast-path detection
(`FastPath::CountByField`, `GroupShape::is_count_by_field`, `is_sort_limit_pattern`,
`AccumulatorKind::is_index_minmax`) computed a value that `aggregate.rs` immediately discarded; the
real index-based per-field count is decided independently by `GroupStage::can_use_index` /
`try_index_based_execute_with_context`, so removing the discarded detection collapses the two sources
of truth (#6) to one. Net effect: ~200 lines deleted, the discarded `FastPath::CountByField` match arm
in `aggregate.rs` removed, no behavior change (full suite + clippy + fmt green). The live optimizer
surface (`analyze_pipeline`, `GroupShape`/`is_count_only`, `FastPath::CountOnly`, the $sort+$limit
Top-K hint) is unchanged.

### Fixed — aggregate CountOnly fast path: spurious empty-input document + multiplier overflow (mcp-server v1.0.533, core v0.3.339)

Two fast-path/slow-path divergences in the aggregation planner's CountOnly optimization
(`collection_core/aggregate.rs`), found reviewing `aggregation/optimizer.rs` and its consumers.

1. **Empty input emitted a spurious group document.** For `[{$group: {_id: null, n: {$sum: 1}}}]`
   the planner takes a `count_documents()` fast path and unconditionally built
   `[{_id: null, n: 0}]`. But MongoDB — and IronBase's own streaming `$group` path
   (`group_stage::execute_streaming_with_context`, which iterates an empty `groups` map and
   returns `[]`) — produce **no** document for a `_id: null` group over zero input rows. So on an
   empty collection, or when a leading `$match` filters everything out, the fast path returned
   `[{_id: null, n: 0}]` where the non-optimized path returned `[]`. Fixed by skipping the output
   document when `include_id && count == 0` (the `$group` form); the `$count` stage keeps
   `include_id == false` and still emits `{field: 0}`, consistent with the streaming `$count`
   branch in `pipeline.rs`.

2. **Multiplier could overflow.** `result_count = (count as i64) * multiplier` used plain `*`,
   which panics in debug builds and silently wraps in release on overflow — e.g.
   `[{$group: {_id: null, t: {$sum: 9223372036854775807}}}]` over a multi-doc collection. The
   streaming accumulator path saturates (`saturating_add`/`saturating_mul` in
   `stages/accumulator.rs`); the fast path now uses `saturating_mul` to match.

New regression tests in `aggregation_accumulator_tests.rs`: `test_count_fastpath_empty_input_returns_no_doc`,
`test_count_fastpath_empty_input_with_trailing_project`, `test_count_fastpath_saturates_multiplier_overflow`.

### Fixed — concurrent upsert on the same filter created duplicate documents (audit P2-4) (mcp-server v1.0.532, core v0.3.338)

`update_one_with_options` implements upsert as `update_one()` (the match — which releases all
locks) **then** `insert_one()`, with no lock spanning the two. Two concurrent upserts on the same
filter (no matching doc, no application-level unique index) could therefore **both** observe
`matched == 0` and each insert → duplicate documents. Empirically reproduced: 8 threads upserting one
filter produced 2–8 documents instead of 1.

The audit's "just hold the collection write lock" turned out to be unsafe: every collection has a
unique `_id` index, so `collection_has_unique_index` is always true and `insert_one` **always** takes
the per-collection write lock — reusing it to wrap the upsert would reentrant-deadlock. The fix adds a
**dedicated per-collection upsert lock** (`collection_upsert_locks`, mirroring `collection_write_locks`)
held across the whole match→insert window. It is distinct from the write lock `insert_one` takes, so
there is no reentrancy; lock order is always upsert_lock → collection_write_lock (no ABBA). Applied to
both `update_one_with_options` variants (generic Safe path and the MemoryStorage path). With an
application unique index the constraint already prevented the duplicate; the lock now also covers the
no-unique-index case.

New `upsert_toctou_test`: concurrent same-filter guards on both the in-memory and Safe (file-backed)
paths assert exactly one document results (these **fail on the pre-fix code**, which is how the bug's
reachability was confirmed before fixing), plus a sequential insert-then-update sanity check.

### Fixed — delete was not atomic: reversed lock order + concurrent double-decrement (audit P2-3) (mcp-server v1.0.531, core v0.3.337)

Every delete write path de-indexed the document **before** acquiring the storage write lock
(`remove_from_indexes()` then `storage.write()`), and read the target lock-free. This reversed the
storage→indexes lock order the rest of the engine follows (#75) and, more seriously, opened a window
where two concurrent deletes of the same document could **both** pass the lock-free live read and each
write a tombstone + `adjust_live_count(-1)` → the live count silently drifted below the true value.
`update_one_prepare` already did this correctly (storage lock held across the index mutation); the
delete paths had diverged because the logic was copy-pasted across **seven** sites.

All delete paths now funnel through a single chokepoint, `CollectionCore::tombstone_doc_atomic`, which
acquires the storage write lock, **re-reads** the document under it (skipping a row already tombstoned by
a concurrent writer, and re-matching the query when given), writes the tombstone, then de-indexes — all
in one critical section, lock order storage→indexes. Callers fixed:

- **delete_one:** `delete_one_prepare` (Safe), `delete_one_raw` (in-memory / Unsafe),
  `delete_one_persist_batch` (Batch). As a side effect `delete_one_raw` now also resolves a string `_id`
  to its stored integer form (`resolve_stored_id`), matching what `delete_one_prepare` already did.
- **delete_many:** `delete_many_raw_with_docs` (in-memory / Unsafe) and the Safe bulk
  `delete_many_persist`. `DeleteManyPrepared` dropped its precomputed `tombstone_writes` + `index_removals`
  lists — the persist re-reads each doc under the lock instead, so there is nothing stale to write and the
  prepare/persist contract shrinks to `deleted` + `wal_entries`.

New `delete_one_atomicity_test` (13 tests) includes concurrent same-`_id` / same-filter guards for both
delete_one and delete_many (in-memory raw path and Safe prepare/persist path) that assert each doc is
deleted exactly once and the live count drops by exactly the matched count — these fail on the pre-fix
code. The `update_one_persist_batch` update path shares the index-before-storage ordering and is out of
this delete-focused fix's scope.
### Fixed — a torn WAL tail (crash mid-append) bricked database startup (mcp-server v1.0.530, core v0.3.336)

`WALEntryIterator::read_next` treated a short read on the entry **header** as a
clean end-of-log (`Ok(None)`) but used a bare `?` on the **data** and **checksum**
reads. A crash while appending a WAL record leaves a torn trailing entry (header
written, data/checksum partial) — the bare `?` surfaced that as
`Err(UnexpectedEof)`, which `recover()` propagated, so **`recover_from_wal`
aborted and the database failed to reopen** after an ordinary crash, even though
the torn entry was never committed.

A short read on the data/checksum is now handled like a short header: the partial
trailing entry (and anything after it) is discarded as a clean end-of-log, which
is the standard WAL recovery semantics — the records before it were fully written
and fsync'd, the torn one never committed. A genuine checksum **mismatch** on a
complete-length entry still returns `WALCorruption` (loud failure, unchanged), so
real corruption is not silently swallowed. New `test_iterator_discards_torn_trailing_entry`
covers truncation mid-data and mid-checksum across the prior complete entries.
### Fixed — multi-instance file lock could be bypassed → two live writers / corruption (mcp-server v1.0.529, core v0.3.335)

`StorageEngine::open` guards single-writer access with an `fs2` exclusive advisory
lock on a sibling `<db>.lock` file. The previous PID-based "stale lock" recovery
made that guarantee bypassable (audit 2026-06-08 P0-1, empirically reproduced):
on a failed `try_lock_exclusive` it read the PID written in the lock file and, if
that PID looked dead, **unlinked and re-created** the lock file before re-locking.
But `try_lock_exclusive` fails only when a **live** process holds the flock, while
the PID could lag (a holder mid-acquire had not rewritten it) or read as dead
across users (`kill(pid, 0)` → `EPERM` for another uid). Because the flock is
per-inode, concurrent recoverers each unlinked the live holder's inode and locked
a **fresh** one — so two openers could both succeed on the same `.mlite` → two
live writers → corruption.

The stale-detection (and `is_process_alive`, with its `kill`/`tasklist` probes) is
removed entirely: the OS already releases the advisory lock when the holding
process dies (crash / SIGKILL) or closes the fd, so a leftover `.lock` file is
harmless and the next `try_lock_exclusive` simply succeeds. A genuine OS/FS lock
fault (`ENOLCK`/`EIO`) is now surfaced instead of masked as `DatabaseLocked`. The
lock path is derived by **appending** `.lock` (`format!("{path}.lock")`) rather
than `with_extension`, so distinct databases like `foo` and `foo.mlite` no longer
collide on one `foo.mlite.lock`. Regression tests cover the bypass, crash-recovery
reopen, and the path collision. (Local-filesystem guarantee; advisory locks are
host-local on NFS, as documented.)

### Refactored — unify the four QueryPlan executors behind one range chokepoint (mcp-server v1.0.528, core v0.3.334)

Audit finding #8: a single `QueryPlan` was interpreted by **four** hand-synced executors — the two
`count_with_plan` blocks (`collection_core/count.rs`), `collect_doc_ids_from_plan`
(`collection_core/mod.rs`), and `FindCursor::new_index_scan_from_plan` (`collection_core/cursor.rs`).
Every plan→index-range fix had to be mirrored 2–4×, and the numeric Int/Float two-bucket fix once
missed the cursor, shipping a bug where `find_streaming` (and aggregation `$match`) silently dropped
Float-keyed docs.

The plan→index key-range derivation now lives **once** in `ironbase-core/src/index/plan_ranges.rs`
(`PlanRanges::from_plan` + the `BPlusTree::count_exact` / `scan_ranges` consumers), read by three thin
modes: count-exact (O(1), no post-filter), materialized find, and the streaming cursor (single
contiguous range only). The four call sites collapse to adapters; `count_numeric_buckets` /
`scan_numeric_buckets` / `max_string_key` are subsumed and removed. Net ~−600 lines of duplicated
derivation. Behavior-preserving, with a new 3-way `count == find == cursor == scan` parity oracle
(file-backed streaming) that guards the cursor path the suite never exercised before. The
unbounded-end non-numeric range now uses `IndexKey::MaxKey` consistently across all three executors
(was `max_string_key()` in count/find vs `MaxKey` in the cursor).

### Fixed — two pre-existing count/find divergences surfaced by the #8 review (mcp-server v1.0.528, core v0.3.334)

- **Single-sided non-numeric range over-counted on `count`.** A typed range with a defaulted open
  end that crosses key-type buckets (e.g. `{f: {$lt: "z"}}` → `[Null, "z"]`) was treated as exact,
  so `count_documents` summed the Int/Float/Bool keys the operator can never match (`count = 6` vs
  `find = 1` on mixed-type data). `PlanRanges::from_plan` now marks such a range non-exact via a
  type-homogeneity check (`QueryPlanner::index_key_type_bucket`), routing `count` through the
  index-narrowed post-filter to match `find`.
- **Numeric range `find(...).sort({field})` returned DocumentId order.** A numeric Int/Float
  two-bucket scan yields DocumentId-sorted ids, but `collect_doc_ids_from_plan` reported
  `uses_index_sort = true`, skipping the in-memory sort. Index-sort is now claimed only for a single
  contiguous (index-ordered) scan, so multi-bucket numeric ranges (and multi-regex unions) re-sort
  correctly.

### Fixed — query-planner correctness: 11 count/find divergence & incomplete-result bugs (mcp-server v1.0.527, core v0.3.333)

A multi-agent review of the query planner (`ironbase-core/src/query_planner.rs` and its
consumers `count.rs` / `collection_core/mod.rs` / `cursor.rs` / `index/btree.rs` / `index/key.rs`)
found and fixed 11 verified bugs. The umbrella cause for most: `count_documents`'s
fully-covered fast path trusts the index plan **without re-verifying** against the query, while
`find` always post-filters — so the two silently diverged.

- **`$in` with an object/array element** collapsed to `IndexKey::Null` (the audit #27-A
  `is_indexable_value` guard existed only for equality). `collect_in_candidates` now skips the
  candidate so the collection scan does proper deep equality.
- **`$in` with duplicate values** double-counted on the fast path → planner now dedups keys.
- **`$and` of two same-field membership ops** (`{$in}∧{$in}`, `{$ne}∧{$ne}`) silently dropped
  the first via a serde-map overwrite → `resolve_range_conditions` bails out on operator collision.
- **`query_fully_covered_by_plan`** only checked the field *name*; an operator the plan does not
  encode (e.g. `{$gte,$ne}`, `{$in,$gte}`, `{$gte,$type}`) was dropped → it now requires the plan
  to cover **every** operator on the field, else routes through the post-filter path.
- **Case-insensitive index** was eligible for case-sensitive equality/range/regex selection (its
  lowercased keys miss uppercase values) → CI indexes are now excluded from CS index selection
  (usable only in the `(?i)` regex branch).
- **Regex prefix upper bound** was `prefix + U+10FFFF` *inclusive*, dropping values of the form
  `prefix + U+10FFFF + …` → now a true half-open `[prefix, successor)` bound.
- **Non-exact / case-insensitive regex count** used the raw range count (no pattern re-check) →
  now routed through the index-narrowed post-filter (also makes `explain` honest and uses the
  index for `^a.*` counts instead of a full scan).
- **Numeric range over a field mixing integers and floats**: `IndexKey` orders all `Int` below
  all `Float`, so `[Int(18), Int(65)]` never reached `Float` keys — `find`/`count` silently
  dropped fractional/`x.0`-float docs. Range scans now cover **both** the Int and Float buckets
  (`numeric_range_buckets`), in find, count, and the streaming cursor.
- **Mixed-type range** (`{$gte: 5, $lte: "z"}`) over-counted the fast path → `analyze_range_query_v2`
  now rejects type-mismatched bounds (mirrors the merge-path guard).
- **Multikey (array) index** counted index *entries*, not distinct documents, on the fast path →
  multikey plans now use the index-narrowed path, which dedups doc_ids up front.

Internal-only: all new helpers are `pub(crate)`; the public crate API is unchanged. Known
limitation (documented, not fixed): a case-insensitive index keys with `str::to_lowercase` while
`(?i)` regex matches with Unicode case folding — they diverge for a few non-ASCII scalars
(Greek final sigma, `İ`, `ß`); no impact on ASCII / Hungarian-accented data.

### Fixed — `find` `_id` fast path now applies `projection` (was silently ignored) (mcp-server v1.0.526, core v0.3.332)

A code-review of the core fast-path system found that `find_with_options`'s `_id` and `_id $in`
fast paths (taken when `sort` is absent) returned the **full document**, never applying
`options.projection` — the projection was only *validated* at the function top, then dropped. The
slow path (taken when a sort is present) applies it. So the same `{"_id": 5}` query with a
projection returned different shapes depending on whether a sort was present, and a caller
projecting out a large/sensitive field would still receive it on the fast path.

- **Fix:** both `_id` fast-path branches now apply the existing `find_options::apply_projection`
  (a no-op when no projection is set) before returning — identical to the slow path. The common
  projection-less `_id` lookup stays O(1) with zero overhead. (`collection_core/mod.rs`)
- **Test:** new `test_id_fast_path_applies_projection` asserts the fast path projects and that the
  fast-path and slow-path (`+sort`) results are byte-identical — the path that was previously
  uncovered by any test.
- **Doc cleanup:** removed a stale `search_and_with_ctx` comment that still referenced the private
  top-k heap deleted in the v1.0.525 delegation. (`fulltext.rs`)

### Changed — fulltext `top_k_scored` now delegates to the shared generic top-k instead of a private heap (mcp-server v1.0.525, core v0.3.331)

P1-4 code-review follow-up. The previous commit added a fulltext-private `BinaryHeap<(Reverse<OrderedScore>, DocumentId)>` for `top_k_scored`, but the codebase already has a generic comparator-based bounded top-k (`collection_core::topk::topk_select_with_skip`) that the sibling `collection_core/search.rs` already uses for score-based `(doc_id, f64)` selection. This commit removes the duplicate, finishing the consolidation the P1-4 change set out to do.

- **Delegate to the generic helper.** `FulltextIndex::top_k_scored` now calls `topk_select_with_skip(scored.filter(|s| s >= min), skip, limit, cmp)` with a `(score desc, doc_id asc)` comparator. `mod topk` is now `pub(crate)` so `fulltext.rs` can reach it. One bounded-top-k implementation fewer to keep in sync. (`fulltext.rs`, `collection_core/mod.rs`)
- **Dead code removed.** The private `OrderedScore` wrapper and the now-unused `BinaryHeap` import are gone (the comparator closure subsumes them).
- **NaN handling restored to the OR-path's original semantics.** The pre-filter `filter(|(_, s)| *s >= min)` drops NaN scores (`NaN >= min` is false), matching the OR paths' behaviour before P1-4 (the interim private heap had kept NaN and sorted it last). Unreachable in practice — BM25 `term_score` cannot produce NaN — but it removes a latent semantic drift the review flagged.

### Changed — fulltext search top-k unified into one bounded helper; the OR path no longer full-sorts every match (mcp-server v1.0.524, core v0.3.330)

Scalability audit item **P1-4** (100GB+ roadmap). The audit's billing was largely already
addressed: the smallest-first AND-merge it called for already existed in `search_and_with_ctx`
(rarest-token-first intersection, scoring only the intersection candidates, plus a Phase-4 top-k
heap), and the "candidate cap on `doc_scores`" is not applicable — the BM25 score of a doc is the
sum of its per-token contributions, so every matching doc must be scored (the `doc_scores` /
`matched` maps are O(N) by nature, as `calculate_candidate_limit`'s own comment notes). The real
remaining gap was the **OR path** (`search` / `search_with_ctx`, which the `fulltext_search` tool
uses), which still materialized every scored match into a `Vec` and `sort_unstable_by` + truncated.

- **One bounded top-k helper.** New `FulltextIndex::top_k_scored` selects the best `skip + limit`
  scored doc_ids via a lazy `BinaryHeap` (no eager `with_capacity(skip+limit)`, mirroring the
  `find` top-k fix) in O(N log k) time / O(k) memory, ranked score-descending then doc_id-ascending
  (NaN scores last). All four search paths — `search`, `search_with_ctx`,
  `search_for_doc_ids_with_ctx`, and the AND `search_and_with_ctx` Phase-4 — now use it, so the
  full-result `Vec` + O(N log N) sort is gone from the OR paths. (`fulltext.rs`)
- **Unified tie ordering.** The AND path's old `(OrderedScore, DocumentId)`-reverse heap ordered
  ties doc_id-*descending*, diverging from the OR path's doc_id-*ascending*. All paths now share
  `top_k_scored`'s doc_id-ascending tie-break — one deterministic ordering across fulltext search.
- **Dead code removed.** `compare_search_results` is gone; the heap key reproduces its ordering, so
  there is one top-k implementation instead of three. The `doc_scores` / `matched` maps remain
  O(N) — that is fundamental to BM25, not debt.

### Fixed — `find` sort+limit uses an O(k) top-k heap, no longer materializes every matched doc before truncating (mcp-server v1.0.523, core v0.3.329)

Scalability audit item **P1-5** (100GB+ roadmap). When a `find` has a sort that no single-field
index can satisfy (a multi-field sort, or a single-field sort with no index on that field),
`QueryExecutionContext` defers the limit (`fetch_limit = None`) and the slow path loaded **every**
matched document into a `Vec` — `try_reserve(doc_count)` and all — before `apply_sort` sorted the
whole thing and pagination truncated it to the limit. On a 50M-row unindexed `sort + limit 10`
that is an O(n) allocation and full sort to return 10 rows. Root cause: there was no top-k path in
`find` (only aggregation had one).

- **Stream the scan into a bounded heap.** Both find paths — `find_with_options` (the collection
  slow path) and `find_with_hint_ext` (the index-hint path) — now detect "in-memory sort required
  AND positive limit" and push documents straight into an O(k) `TopKHeap` (k = skip + limit)
  instead of the Vec. The heap keeps only the k smallest-by-sort docs seen so far, so memory is
  O(k) regardless of how many match. The `try_reserve(doc_count)` O(n) pre-allocation is skipped
  on this path. The heap allocates lazily (not `with_capacity(skip+limit)`), so deep pagination
  over few matches stays O(retained) and an extreme `skip` can't trigger a capacity-overflow panic.
  When an index already sorted+paginated for us, the cheap pre-paginated Vec path is unchanged.
  (`collection_core/mod.rs`, `collection_core/index_ops.rs`)
- **Reused, not reinvented.** The existing `topk_documents_streaming` heap logic
  (`query_executor.rs`) was extracted into a reusable `TopKHeap { new, push, into_sorted }` so the
  fallible document-loading loop (which returns `Result`) can drive it directly; the streaming
  function now wraps the same struct. (`query_executor.rs`)
- **Comparator unified to prevent a sort regression.** The heap ranked mixed-type fields with an
  `Ordering::Equal` fallback while `apply_sort` used a stable `type_priority` fallback — so on a
  mixed-type sort field the heap could evict the *wrong* documents and the top-k set would differ
  from the full sort. `compare_docs_by_sort` now uses the identical `type_priority` fallback
  (shared via `value_utils::type_priority`); top-k results are now byte-for-byte equal to the
  full-sort prefix on any field, mixed types included. (`query_executor.rs`, `value_utils.rs`,
  `find_options.rs`)
- **Implicit RAM-derived cap for an uncapped full sort.** A required in-memory sort with **no
  limit and no explicit `max_response_bytes`** would still materialize everything. Such a query
  now applies an implicit RAM-derived response cap (the `with_safe_defaults` basis,
  `calculate_safe_response_limit`), so the existing per-doc size guard turns a would-be OOM into a
  typed, actionable error instead. On the top-k path the response-size guard applies to the
  bounded ≤limit result rather than the whole scan. (`collection_core/mod.rs`,
  `collection_core/index_ops.rs`)
- **Stable top-k on tied keys.** The heap carries a scan-sequence tiebreaker, so on tied sort
  keys it retains and orders the same documents as the old stable full sort + truncate (first-k by
  scan order) — byte-for-byte. Without it the `BinaryHeap` could evict an arbitrary tied document
  and return a different, run-to-run nondeterministic page. (`query_executor.rs`)
- **Sort-direction validation is path-independent.** `validate_sort_directions` now runs at every
  find entry point, so an invalid direction (e.g. `2`) is rejected whether or not a limit is
  present. Previously only the full-sort path called `apply_sort`'s validator, so the top-k and
  index-sorted paths silently accepted (and mis-sorted) invalid directions. (`find_options.rs`,
  `collection_core/mod.rs`, `collection_core/index_ops.rs`)

### Fixed — vector index ceiling is RAM-derived, no longer a fixed 100K cap that could silently lose data (mcp-server v1.0.522, core v0.3.328)

Scalability audit item **P0-2** (100GB+ roadmap). The hard `DEFAULT_MAX_VECTORS = 100_000`
ceiling is a latent data-loss flaw at scale: once a vector index left at the default cap grows
past 100K vectors, the HNSW insert returns `OutOfMemory`, every auto-index caller logs-and-drops
it while the document is already persisted, so those documents silently never appear in vector
search. (A 2026-06-05 audit of the production `docs.mlite` found **no current loss** — its main
`docs` index had been given an explicit `262144` cap and is fully indexed at 191207/262144 — but
any index left at the default 100K sentinel hits this the moment it crosses 100K.) Root cause:
the fixed cap, fixed here by making the **default** ceiling RAM-derived (an explicit non-default
`max_vectors` like `docs`'s `262144` is still honoured verbatim).

- **RAM-derived ceiling.** `DEFAULT_MAX_VECTORS` now doubles as an "auto" sentinel: an index
  whose `max_vectors` is the default resolves at runtime to a memory-budgeted limit
  (`calculate_max_vectors` / `max_vectors_for_budget`, 50% of available RAM ÷ per-vector cost),
  mirroring `index::traits::calculate_lazy_threshold()`. The limit is **never persisted** — it
  lives in a `#[serde(skip)] HnswIndex::effective_max_vectors: Option<usize>` resolved lazily on
  first insert (`effective_ceiling()`), so existing on-disk indexes (and DBs moved between
  machines) re-derive the ceiling for the current box with **no format change**. The value only
  ever *raises* the legacy 100K floor, never lowers it, and is additionally floored at the
  index's own active population so a large index reopened on a memory-constrained box never
  rejects or `rebuild()`-truncates vectors it already holds. (`vector/config.rs`, `vector/hnsw.rs`)
- **Rejection stays swallowed (logged), deliberately NOT propagated.** A code review showed that
  propagating the `OutOfMemory` out of the auto-index callers corrupts atomicity: the durable
  (`insert_one_persist`) and batch (`persist_buffered_operations`) paths write storage and commit
  the WAL **before** the index step, so a propagated error leaves a persisted "ghost" document
  the caller is told failed — or aborts an entire batch transaction, discarding unrelated ops.
  The three auto-index sites therefore keep `log_error`/`warn`-and-continue, uniform with the
  fulltext swallow and the lazy HNSW rebuild path. With the RAM-derived ceiling a genuine hit is
  reachable only at true RAM exhaustion; there the document is still stored and findable, and the
  drop is logged (a visible degradation at a real resource limit, not a hidden dummy fallback).
- **Hardening:** the per-node `try_reserve` growth increment no longer clamps to the ceiling
  (orphan-heavy indexes could clamp it to 0, leaving the subsequent `push` to reallocate
  unguarded and abort the process); `effective_max_vectors` is an `Option` (not a `0` sentinel)
  so an explicit `max_vectors == 0` is not mistaken for "unresolved"; and the per-vector cost is
  a single shared `per_vector_bytes()` reused by `estimate_memory_bytes`.
- Regression-guarded by `test_vector_overflow_is_swallowed_not_propagated` (atomicity),
  `default_config_resolves_ram_derived_ceiling_lazily` + `explicit_small_cap_rejects_overflow`
  (limit resolution), and `max_vectors_for_budget` / `resolve_max_vectors` arithmetic tests;
  HNSW recall gates and the full ironbase-core suite stay green.

### Performance — compaction snapshot no longer deep-clones the catalog under the write lock (mcp-server v1.0.521, core v0.3.327)

Scalability audit item **P0-1** (100GB+ roadmap). `StorageEngine.collections` is now held
behind an `Arc<HashMap<…>>` so the catalog can be snapshotted copy-on-write.

- **`compact_prepare` (Phase A) took an O(N) deep clone of the entire collection catalog
  under the global `storage.write()` lock.** On a large database the `document_catalog`
  (`HashMap<DocumentId,u64>`) + `document_order` of every collection is tens of millions of
  entries (multi-GB); cloning it while holding the write lock stalled **all** writes for
  seconds at the start of every compaction. Now Phase A takes an O(1) `Arc::clone` snapshot and
  releases the lock immediately. The frozen snapshot drives the lock-free Phase-B scan and the
  Phase-C catch-up diff exactly as before. (`storage/compaction.rs`, `database/maintenance.rs`)
- **Copy-on-write semantics.** All catalog mutations go through a new private
  `StorageEngine::collections_mut()` (`Arc::make_mut`). While a compaction snapshot is alive,
  the *first* concurrent write deep-clones the catalog once; every other write is O(1). An
  idle or read-only compaction pays **zero** clones. Worst case is therefore one deferred clone
  borne by a single writer, versus the previous unconditional clone under the lock. Reads are
  unchanged (via `Deref`); the public API (`collections_ref`, `get_collection_meta_mut`, …) is
  untouched. (`storage/mod.rs`, `storage/metadata.rs`)
- Regression-guarded by `compact_prepare_snapshot_is_cow_not_deep_clone` (asserts `Arc::ptr_eq`
  before the first mutation and divergence after) plus the full storage + compaction suites.

### Fixed — checkpoint/compact durability regressions from PR #89 (mcp-server v1.0.520, core v0.3.326)

Three correctness regressions introduced by the scalability batch-1 split (PR #89, v1.0.519),
fixed before deploy. All in the storage durability path (`ironbase-core`).

- **Data loss (HIGH) — concurrent write lost across `checkpoint_wal_only`.** The two-phase
  checkpoint serializes metadata under `storage.read()` (Phase A), releases it, then clears the
  WAL under `storage.write()` (Phase B). When Phase A saw clean metadata it returned `None`; the
  P1-3 split then made the Phase-B `None` arm clear the WAL unconditionally. An insert committing
  in the gap between the two phases dirties the in-memory catalog and writes its only durable
  record to the WAL — clearing it without flushing stranded that committed document on a crash
  before the next checkpoint. Fix: the `None` arm now re-checks `is_metadata_dirty()` under the
  Phase-B write lock and runs a full `checkpoint()` (flush-then-clear) when dirty, restoring the
  pre-PR-89 `_ => checkpoint()` safety. (`database/maintenance.rs`)
- **`checkpoint_wal_clear_only` did not reset `metadata_snapshot_pending`.** Clearing the WAL
  discards the metadata snapshot it held, so the next `ensure_metadata_snapshot()` must write a
  fresh one; leaving the flag set made it early-return, yielding an empty WAL with no recovery
  base. Now reset after `wal.clear()`, matching every sibling WAL-clearer. (`storage/mod.rs`)
- **`last_compact_size` reached the Header only at `close()`.** The Drop/crash path persisted the
  tx_id watermark but not the compaction-size baseline, so a process that compacted then dropped
  (or crashed) without an explicit `close()` lost it → `bloat_ratio = +inf` → the auto-compact
  rewrote the whole file on the next start (P1-7). Now persisted into the Header at compact time
  (under the storage write lock, in both the blocking and non-blocking compact paths), which marks
  metadata dirty so Drop's `flush()` and the next checkpoint both write it. (`database/maintenance.rs`)

### Fixed — `search` context budget collapsed broad queries (mcp-server v1.0.518)

The `search` tool's response contract (`retrieval/contract.rs`) spent its 12 000-char
context budget **depth-first**: it emitted every passage of the first document before the
next, so one large document (e.g. 10 × ~1000-char passages) consumed ~70 % of the budget and
all remaining matched documents were dropped with empty passages. A broad query (`fékerőmérő`:
602 matching documents, 194 from the shared engine) returned only **4**, and `limit` was
effectively ignored. The fix allocates the budget **breadth-first** (Pass 1: one passage per
document up to `limit`; Pass 2: fill the remainder with further passages), so `count` reflects
matched documents up to `limit`, each with ≥1 representative passage. Budget-dropped documents
are surfaced via a new `dropped_due_to_budget` field (P6). Pure response-shaping change — the
shared `retrieve_and_fuse`/`build_doc_groups` engine and `db_hybrid_search` are unchanged.

### BREAKING — MCP tool naming canonicalization + index consolidation (mcp-server v1.0.509)

Single canonical naming convention (`<resource>_<verb>`, noun-first, full words) plus
consolidation of the per-subtype index tools. **No aliases** — old names are gone.
Tool count: 93 → 87.

**Renamed (14):**

| Old | New |
|-----|-----|
| `count_documents` | `count` |
| `begin_transaction` | `transaction_begin` |
| `commit_transaction` | `transaction_commit` |
| `rollback_transaction` | `transaction_rollback` |
| `insert_one_tx` | `transaction_insert_one` |
| `update_one_tx` | `transaction_update_one` |
| `delete_one_tx` | `transaction_delete_one` |
| `admin_list_all_collections` | `admin_collection_list` |
| `admin_create_system_collection` | `admin_collection_create_system` |
| `admin_set_collection_flags` | `admin_collection_set_flags` |
| `admin_drop_protected` | `admin_collection_drop_protected` |
| `rag_load_all_chunks` | `rag_chunks_load` |
| `embed_list_models` | `embed_models_list` |
| `listener_add` | `listener_create` |

**Index consolidation — 6 tools removed**, folded into generic tools via a `type`
parameter (`btree` default | `fulltext` | `fuzzy` | `vector`):

- Removed: `index_create_fulltext`, `index_create_fuzzy`, `index_create_vector`,
  `index_list_fulltext`, `index_list_vector`, `index_drop_vector`.
- `index_create` gains `type` + per-type fields (server-side per-type validation;
  no top-level `oneOf`, per Anthropic schema constraint).
- `index_list` gains an optional `type` filter, and **now includes fuzzy indexes**
  when listing all subtypes (previously a silent omission).
- `index_drop` already handled all subtypes; vector drops are routed to the dedicated
  cleanup (removes the on-disk HNSW cache file + `vector_indexes` metadata that the
  generic path left stale).
- `index_stats` gains `type` (fulltext → num_documents/num_tokens, fuzzy → num_entries,
  vector → vector_count).
- `vector_search` is unchanged.

New core/adapter support: `CollectionCore::list_fuzzy_indexes()` (ironbase-core) +
`IronBaseAdapter::list_fuzzy_indexes()` (mcp-server). Rhai `db_*` scripting functions
are a separate namespace and are unchanged.

### Changed — internal cleanup from code review (mcp-server v1.0.507; no API change)

Altitude/cleanup follow-ups to the v1.0.505–506 work; no user-visible behavior change.

- **ACL reload is policy-table-driven**: the post-call live `AclConfig` reload no
  longer keys off a hardcoded `matches!(name, "acl_set"|...)` name-list in
  `engine.rs` (the scattered-list anti-pattern the `tool_policy()` table removed).
  `ToolPolicy` gains a `mutates_acl` axis; `engine.rs` reloads when
  `tool_policy(name).mutates_acl`. A future ACL-mutating tool gets the reload for
  free from its policy entry. Parity test: `test_tool_policy_mutates_acl_axis`.
- **Documented the deliberate admin-key enforcement split**: `admin_key` is gated
  in `dispatch_tool` (not `engine.rs`) because the stdio transport bypasses
  `execute_tool`; the `ToolPolicy::admin_key` doc now states this so it is not
  "consolidated" into `check_acl` (which would drop the gate on stdio).
- **Rhai `db_hybrid_search` params**: replaced the ~15 hand-copied option inserts
  with `map_to_json(&opts)` bulk-passthrough + injection of the Rhai-specific
  defaults; the Rhai surface now tracks new `HybridSearchParams` fields
  automatically instead of drifting.
- **Grouped hybrid search skips the wasted adjacent-chunk merge**: in
  `group_by_document` mode `build_doc_groups` re-fetches chunks via its own Phase-2
  search, so `retrieve_and_fuse` no longer runs `merge_adjacent_chunks` there
  (doc ordering is unaffected — merge preserves each doc's max score).
- **De-duplicated integration-test plumbing**: `create_test_adapter`/`dispatch_ok`/
  `dispatch_err` moved to `tests/common/mod.rs` (shared by `mcp_tests.rs` and
  `retrieval_eval.rs`).

### Fixed (mcp-server v1.0.506) — multi-field non-RAG document qualification

- **Multi-field document-scope queries returned 0 results on non-RAG collections.**
  The v1.0.505 non-RAG fix (`qualify_documents` keying the filter on `_id` instead
  of a `doc_id` the documents don't carry) covered only the single-field path. The
  multi-field union in `apply_document_qualification` (and `qualified_doc_count`)
  still hardcoded `doc_id`, so a non-RAG collection with 2+ fulltext-indexed fields
  + a multi-word `match_scope="document"` query qualified an empty set → 0 hits.
  The union is now key-agnostic (honors `_id` or `doc_id`) and preserves native id
  Values. Regression test: `hybrid::pipeline_integration_tests::multi_field_non_rag_document_scope_qualifies`.

### Removed / BREAKING (mcp-server v1.0.505) — deprecated tools + dead code cleanup

- **`hybrid_search` MCP tool removed** (superseded by `search`; tool count 94 → 92).
  This supersedes the v1.0.504 note below that `hybrid_search` is "still available".
  The shared RRF pipeline (`hybrid::retrieve_and_fuse` + `build_doc_groups`) is
  retained — `search` and the Rhai `db_hybrid_search` use it. The tool's #68/#71/#72
  regression tests are ported in-crate (`hybrid::pipeline_integration_tests`).
- **`vector_search_filter` MCP tool removed.** `adapter.vector_search_with_filter`
  is retained (used by the `search`/hybrid pipeline and Rhai `db_vector_search_filter`).
- **Rhai `db_hybrid_search` consolidated**: was a ~380-line parallel reimplementation
  of the fusion pipeline (and its own provider resolution); rewritten as thin glue
  delegating to the shared `retrieve_and_fuse` + `build_doc_groups`. One fusion path now.
- **Deprecated Rust items removed**: `commit_transaction_with_indexes`,
  `adapter.find_with_hint`, and the legacy `GroupStage::execute` /
  `Accumulator::update` / `update_with_limits` cluster (tests migrated to
  `execute_streaming`).

### Fixed (mcp-server v1.0.505)

- **ACL changes now take effect immediately**: `acl_set`/`acl_delete`/`acl_cleanup`
  reload the live in-memory `AclConfig` in `execute_tool` (previously the persisted
  rule only applied after a server restart — verified on production).
- **`db_stats`/`db_compact`/`db_checkpoint` fail-open closed**: these were marked
  Admin but had no system-collection scope and no localhost gate, so the ACL check
  was skipped entirely (`db_stats` leaked the full collection catalog to an Internal
  caller). They are now loopback-only, consistent with `db_open`.
- **`fulltext_search match_scope="document"` returned 0 on non-RAG collections**:
  `qualify_documents` now intersects posting lists on the native `_id` for
  collections without a parent `doc_id` field.

### Changed (mcp-server v1.0.505)

- **ACL authorization is table-driven**: a single declarative `tool_policy()` table
  is the source of truth for all four axes (permission, system collection, localhost,
  admin key); `get_required_permission` / `get_system_collection_for_tool` /
  `requires_localhost` are thin projections and the admin-key gate is centralized in
  `dispatch_tool`.

### Tooling — retrieval evaluation harness (redesign §12; no runtime change)

- **`mcp-server/tests/retrieval_eval.rs`** — the measurement foundation that gates
  every staged retrieval change (the "no heuristics → must measure" enforcement,
  P3). Provides correct, **hand-computed-unit-tested** metric implementations
  (nDCG@k, Recall@k, abstention precision/recall), a `LabeledQuery` data format,
  and a quality gate on a labeled set. (In v1.0.505 the `hybrid_search` baseline was
  dropped with that tool; the gate became a self-contained absolute nDCG/Recall floor.)
  Real per-corpus labels (rdocs + the long manual) are a separate data step; the
  synthetic seed proves the harness and guards regressions.
- **Design-doc ordering correction (`docs/HYBRID_RETRIEVAL_REDESIGN.md` v3.1)**:
  Stage B ("`max` fusion") was wrongly listed as implementable right after Stage A.
  `max(P_v, P_t)` consumes **calibrated** probabilities (Stage C); on raw cosine +
  raw BM25 it is meaningless. RRF (rank-based, scale-free) stays as the fusion
  through Stage A and until calibration ships. Stage B is reordered to depend on
  Stage C, with the eval harness as the shared gate.

### Added (mcp-server v1.0.504) — `search` tool: intent-shaped hybrid retrieval (redesign Stage A)

First stage of the hybrid-retrieval redesign (`docs/HYBRID_RETRIEVAL_REDESIGN.md`,
`docs/STAGE_A_IMPLEMENTATION_PLAN.md`). At the time, additive and low-risk —
`hybrid_search` was unchanged and still available. **(Superseded in v1.0.505:
`hybrid_search` is removed; `search` is the sole retrieval tool.)** The `search`
tool is an intent-shaped façade built over the *existing* RRF fusion — no new
retrieval primitive.

- **New MCP tool `search(collection, query, filter?, limit?, format?, debug?)`** —
  an intent-only surface (~4 effective params vs `hybrid_search`'s 23). Retrieval
  mechanism (weights, `rrf_k`, `match_scope`, merge, caps, …) is server-owned;
  passing such a param is **rejected with a pointer to the config**, never silently
  ignored (P6).
- **Document-anchored compact contract** (small-model optimized): ranked source
  documents, each with overlap-merged **passages** carrying *only* text — **no
  `embedding` arrays, no `_`-prefixed engine metadata, no chunk-tracking fields**.
  The headline token-economy win for a small local consumer (qwen3.5:9b); a
  regression test asserts the `search` payload is smaller than the equivalent
  `hybrid_search` response.
- **`format: "context_block"`** returns a citation-marked text block ready to paste
  into a prompt; `"structured"` (default) returns documents+passages.
- **Token budget**: trimmed to a configured character budget (least-relevant
  passages dropped) with a surfaced `trimmed` flag.
- **Honest verdict**: Stage A makes no absolute-relevance/abstention claims →
  `verdict` is always `"unknown"` (four-state contract, redesign §9; calibration is
  the gated Stage C–E track).
- **Graceful degradation (P7)**: with no embedding provider, `search` falls back to
  BM25-only and **surfaces it** (`degraded` field), never silently.
- Internals: the shared retrieve+fuse pipeline (STEP 1–6) is extracted into
  `hybrid::retrieve_and_fuse` and the two-phase grouped builder into
  `hybrid::build_doc_groups` (both `pub(crate)`, behavior-preserving). `search`
  calls these **directly** — no JSON round-trip into `hybrid_search` and no
  re-parse of its response shape; `contract::assemble` consumes `DocGroup`s.
  New `tools/retrieval/` module (`mod.rs` façade + `contract.rs`), schema in
  `definitions/retrieval.rs`.
- Code-review hardening (folded in): hard token budget that always keeps ≥1
  passage and surfaces over-budget via `trimmed`; multi-chunk doc-field assembly
  excludes the resolved text field (no body duplication for non-`content`
  fields); mechanism-param rejection targets a **known** key set (benign/protocol
  fields tolerated like every other tool) rather than deny-all-unknown;
  non-object arguments get a clear error; a surfaced `dropped_empty_documents`
  count when a qualified doc carries no body text under the resolved field
  (no silent shrink, P6).
- Tests: 6 new integration tests (compact contract / no-internals, mechanism-param
  rejection, benign-unknown-key tolerance, `context_block`, doc-order equivalence
  vs `hybrid_search` grouped, payload-size win). 307 lib + 44 integration + 5
  schema green.

### Added (mcp-server v1.0.503) — `rag_load_all_chunks` tool (#73)

- **New MCP tool `rag_load_all_chunks`** loads every chunk for a given list of `doc_ids` from a RAG collection. Two modes:
  - **Pure load** (`query` omitted): results sorted by `(doc_id, chunk_index)` ASC, no scoring fields on hits. Intended use: UI doc-detail-view, where the client just wants the whole document with overlap-merge applied.
  - **Scored load** (`query` provided): chunks scored via fulltext OR-search filtered to the requested `doc_ids`, sorted by `_score` DESC, every hit carries `_score`. Intended use: RAG context-expansion after `hybrid_search` — the top-K doc_ids come from hybrid, and this tool returns ALL the relevant chunks per doc with `_text_score` so the client can pick its own context budget.
- **Adjacent-chunk merge by default** (`merge_chunks=true`): same algorithm and code path as `hybrid_search` (`fusion::merge_adjacent_chunks`) — overlap removal, table-header dedup (#63), `chunk_merged`/`chunks_in_merge` metadata.
- **`max_chunks_per_doc` parameter** — cap per source document, applied AFTER merge so a merged run counts as one chunk.
- **Empty `doc_ids` returns empty results, not an error** (issue #73 AC4); missing doc_ids in the collection are silently skipped (AC5).
- **Rhai equivalent `db_rag_load_all_chunks(collection, doc_ids)` / `db_rag_load_all_chunks(collection, doc_ids, options)`** — feature parity with the MCP tool, delegating to `tools::rag::dispatch` so the merge/cap/sorting logic stays single-source.

### Hardening (mcp-server v1.0.503) — `hybrid_search` flat-mode `max_chunks_per_doc` (#72)

- **Flat mode now honors `max_chunks_per_doc`** — caps how many chunks from the same `doc_id` survive into the global top-K. The cap is applied AFTER reranking and BEFORE `merge_chunks` / MMR, so an adjacent-merge run counts as a single result (issue #72 AC3): merging an N-chunk overlap-cluster does not silently bypass the cap. Combined with the grouped-mode cap introduced in v1.0.502, one parameter name now means the same thing in both modes — clients no longer need to over-fetch with `limit=500, merge_chunks=False` to ensure cross-doc coverage; `limit=50, max_chunks_per_doc=5` guarantees at least 10 distinct docs in the top-K.

### Hardening (mcp-server v1.0.502) — `hybrid_search group_by_document=true` chunk-shape (#71)

- **Grouped-mode chunks now carry the same chunk-level engine score-fields as flat mode** for chunks that survived the Phase 1 RRF+rerank pipeline: `_rrf_score`, `_final_score`, `_rerank_boost`, `_vector_rank`, `_text_rank`, `_vector_score`, `_text_score`. A Phase 2-only chunk (pulled in by the doc-extension fulltext OR search but never fused in Phase 1) carries only `_text_score`; the absence of `_final_score` etc. is itself the signal that the chunk was not globally ranked. Single source of truth: `apply_score_fields` is now shared by `enrich_result` (flat) and the grouped Phase 2 builder. Before v1.0.502 the grouped builder injected only `_text_score`, so any client that aggregated per-chunk `_final_score` to re-rank documents grouped-mode-side got a degenerated rank that ignored the rerank-boost (empirical Q22/Q23 regression in PeTitanWeb).
- **`max_chunks_per_doc` parameter (grouped mode only in this release)** — caps the length of each group's `chunks[]` array. Applied **after** `lift_common_fields` (so doc-level field promotion sees the full Phase 2 chunk set even when `max_chunks_per_doc=1`) and **before** `total_chunks` accounting (so the response field reflects what the client actually receives). Default `null` = no cap (backward-compatible). The matching flat-mode cap arrives in a follow-up PR (#72); both share one parameter name for a unified client API.

### RAG Pipeline (mcp-server v1.0.494 – v1.0.501)

Comprehensive engineering overview: [`docs/RAG_PIPELINE.md`](docs/RAG_PIPELINE.md).

#### Breaking (v1.0.501)
- **`fulltext_search` response shape is now flat (#68)**, consistent with `hybrid_search`. Document fields move to the top level; engine metadata uses `_`-prefixed keys to avoid colliding with user fields.
  - Before: `{"document": {"_id":1,"title":"T",...}, "score": 6.2, "matched_tokens": [...], "highlights": ...}`
  - After: `{"_id":1,"title":"T",..., "_score": 6.2, "_matched_tokens": [...], "_highlights": ...}`
  - Migration: `hit.document.X → hit.X`, `hit.score → hit._score`, `hit.matched_tokens → hit._matched_tokens`, `hit.highlights → hit._highlights`. The `hybrid_search` parser works for both tools now.
- **`fuzzy_search` response shape is now flat (review follow-up)**, same shape as `fulltext_search`. Hit keys: `<doc fields>`, `_score`, `_matched_value`, `_highlight?`. Brings the entire fulltext-style tool suite to one parser.
- **Rhai `db_fulltext_search`, `db_fuzzy_search`, `db_vector_search` and `db_vector_search_filter` mirror the flat shape** (review follow-up). Same MCP↔Rhai consistency pattern as #66.
- **`vector_search` MCP response confirmed flat across all readers**: MCP `vector_search` already emitted the flat shape (`<doc fields>, _score`); the TUI vector state/renderer was silently reading the pre-flat keys (`document`/`distance` → always null/0.0) — fixed (`VectorSearchResult.distance` renamed to `score`, reads `_score` from the flat hit).
- **`tuti-tui` updated** to consume the flat `fulltext_search` shape (`ironbase-tui/src/modals/fulltext.rs`): reads `_score` and the flat result; the doc-preview helper now also skips `_`-prefixed engine metadata.

#### Hardening (review follow-up, v1.0.501)
- **`GROUP_RESERVED_KEYS` widened** to cover chunk-level engine and structural fields (`chunk_index`, `chunk_total`, `start_char`, `end_char`, `table_header`, `chunk_merged`, `chunks_in_merge`, `_text_score`, `_vector_score`, `_rrf_score`, `_final_score`, `_rerank_boost`, `_vector_rank`, `_text_rank`) **plus the default chunk payload (`content`, `embedding`)** — duplicate ingest can leave every chunk with identical content/embedding; promoting either to the group root would bloat the response (embedding) or mislabel chunk text as doc-level (content). Previously only the four group-root keys were reserved; a coincidentally identical chunk-level field (e.g. all chunks tied on `_text_score`, or every chunk carrying `chunk_merged=true` after a merge run) could lift to the group root, falsely promoting chunk semantics to document semantics. Now those keys stay in `chunks[i]` regardless of value identity. Regression test added.
- **Rhai `db_hybrid_search` now honors `group_by_document` and `match_scope`** — feature parity with the MCP `hybrid_search` tool: STEP 1.5 qualification via the shared `fusion::apply_document_qualification`, Phase 1+2 grouped builder with `lift_common_fields`, and per-chunk `_text_score` annotation. Phase 2 also emits a `tracing::warn!` when a chunk lacks `doc_id` (matching MCP) instead of silently dropping. The Rhai impl returns a `Vec<Dynamic>` of group objects (`{doc_id, best_score, chunk_count, <lifted doc fields>, chunks: [...]}`) when `group_by_document: true`. CLAUDE.md's existing documentation of these options now matches behavior.
- **Stale HTML/Markdown docs updated** (`docs/en/ironbase-guide.html`, `docs/hu/ironbase-guide.html`): the fuzzy/fulltext_search response-shape examples (which were always inaccurate via a `doc` envelope key) now show the flat v1.0.501+ shape. `docs/hu/README.md`'s Python-binding tuple shape is unchanged — that's the PyO3 surface, not MCP.
- **`hybrid_search group_by_document=true` lifts doc-level fields to the group root (#69)**. Keys whose values are identical across ALL chunks of a group (e.g. `title`, `customer`, `year`, `date`, `doc_type`) are moved to the group top level and removed from each `chunks[i]`. Chunk-specific keys (`content`, `_id`, `chunk_index`, `embedding`, `_text_score`, ...) naturally vary across chunks and stay in `chunks[i]`. Generic, no hardcoded field list.
  - **Single-chunk groups are NOT lifted** (review hardening): with one chunk, "all match" is vacuously true on every key; lifting would empty `chunks[0]`. Gated → single-chunk groups keep `chunks[0]` self-contained.
  - **Engine-reserved group-root keys** (`doc_id`, `best_score`, `chunk_count`, `chunks`) are never lifted (review hardening), so a user field that happens to match one of those names cannot overwrite engine metadata at the group root.
  - Migration: `group.chunks[0].title → group.title` for multi-chunk groups (single-chunk groups still expose doc-level fields via `chunks[0].title`).
  - Flat (non-grouped) mode is unchanged.

#### Stale documentation updates (v1.0.501)
- `mcp-server/src/prompts/search.rs` — the `fulltext-search` and fuzzy-search prompt "Response Format" examples updated to the flat shape so LLMs/clients are taught the current contract.

#### Added
- **Contextual chunk embedding** (v1.0.494): `build_embed_text(body, section_path)` prepends a section breadcrumb and flattens markdown tables on the embedded text only; the stored chunk text stays an untouched slice of the source. `strip_markdown_tables` is wired into the embedding path. `db_rag_import` field set now matches `rag_document_import` (`section_path`, `heading_level`).
- **Fenced-code-aware heading detection** (v1.0.494): `# comment` inside ` ``` ` blocks no longer pollutes `section_path`.
- **Idempotent chunk import (#67, v1.0.495)**: new `if_exists` parameter on `rag_document_import` / `embed_document` / Rhai `db_rag_import` — `replace` (default) | `skip` | `error` | `append`. Shared `insert_chunks_idempotent` helper (`helpers.rs`) with safe ordering — captures existing chunk ids via `_id` projection, inserts new, deletes old → never loses good data on partial failure. `should_skip_before_embedding` pre-check skips the expensive embedding call when `skip`/`error` would short-circuit (v1.0.498).
- **Deterministic merge-field resolution (#64, v1.0.496)**: `pick_text_field` resolves the hybrid-search merge field deterministically (content-preferred, lexicographic fallback) — fixes a HashMap-order bug that occasionally caused `merge_adjacent_chunks` to concatenate `title` instead of `content`.
- **Configurable fulltext language (#65, v1.0.497)**: `language` parameter on `rag_document_import` + Rhai `db_rag_import` (default `"none"`, Snowball stemmers for hungarian/english/german). `fulltext_analyze` gains optional `collection`+`field` to inherit the real index `FtsOptions` via the new `adapter.get_fulltext_index_options` — the debugger now reflects exactly how that index tokenizes (`inherited_from_index` response flag).
- **Markdown table header propagation (#63, v1.0.499)**: table-continuation chunks get the `<header>\n<separator>` block prepended (stored in a new `table_header` chunk field), so every retrieved table chunk is self-interpretable. Detection runs on the raw (overlap-free) slice (production default `overlap=100` works). `merge_adjacent_chunks` strips the duplicated header via the stored field — exact, CRLF-safe. `current_table_header` resets on heading change.
- **Multi-field fulltext indexing (#66, v1.0.500)**: new `text_fields` parameter on `rag_collection_create` + `rag_document_import` + Rhai `db_rag_create`/`db_rag_import` — creates an FTS index on every listed field (primary `text_field` always included, deduplicated). `RagConfig` gains `text_fields: Vec<String>` (`#[serde(default)]` → backward-compatible). `hybrid_search` (MCP and Rhai `db_hybrid_search`) defaults to the configured multi-field set when the caller omits `text_fields`. `rag_document_import` auto-creates a `RagConfig` when none exists, so the default applies to import-only workflows too. `rag_collection_stats` reports `text_fields`.

#### Hardened (code review follow-ups)
- `embed_document` now filters `RESERVED_METADATA_KEYS` like `rag_document_import` — user-supplied `metadata.doc_id` can no longer override the chunk's `doc_id` and silently defeat #67 idempotency (v1.0.498). `RESERVED_METADATA_KEYS` consolidated into a single shared definition (`helpers.rs`); `table_header` added.
- `rag_document_import` `language_ignored` warning only fires when the requested language *differs* from the stored config (no false positive on repeated imports with identical arguments) (v1.0.500).
- Multi-field default search intersects with the actually-indexed fields (`resolve_search_text_fields`) — a configured-but-unindexed field (failed creation / later `index_drop`) no longer hard-errors `fulltext_search_multi`; it is silently excluded from the default set. Explicit `text_fields` from the caller is honored as-is (v1.0.500).
- Rhai layer brought in line with MCP: `get_rag_config` carries `text_fields`, `db_hybrid_search` and `db_rag_stats` are consistent with the MCP equivalents (v1.0.500).
- `auto_embed_enable` warns when applied to a chunk-imported collection (verbatim-embed boundary made visible, not silently degraded) (v1.0.494).

### Fixed
- **MCP System Collections Hidden Flag**: `ensure_system_collections()` now fixes flags on existing collections
  - Legacy databases where `_system.scripts` was created before flag system now get `hidden: true`
  - Auto-migrates on MCP server startup - no manual intervention needed

### Added
- **Cross-Process File Locking**: Prevents database corruption from multiple processes
  - Uses `fs2` crate for OS-level exclusive file locks
  - Non-blocking `try_lock_exclusive()` - returns error immediately if locked (deadlock-free)
  - Automatic lock release on process exit or crash
  - New `DatabaseLocked` error type for clear error messages
- **Explicit `close()` Method**: Release file lock without waiting for GC/Drop
  - `DatabaseCore::close()` - flush and release lock for immediate reopening
  - Critical for Python/C# where GC timing is unpredictable
  - Fixes Windows CI test failures with file persistence tests
- **Safe Hot Backup**: Snapshot isolation for consistent backups from running databases
  - Shared lock only during metadata read (~1ms) - DB continues operating
  - Append-only storage guarantees data immutability during backup
  - `concurrent_writes` flag indicates if DB was modified during backup
  - New data automatically included in next incremental backup
- Full GitHub publication readiness (CONTRIBUTING, CODE_OF_CONDUCT, SECURITY)
- CI/CD workflows for all platforms
- **Compound Index Prefix Queries**: Queries on first field of compound index now use index
  - `{"country": "HU"}` uses `(country, city)` compound index via range scan
  - New `IndexKey::MaxKey` sentinel for upper bounds
  - `build_prefix_range()` method for compound prefix bounds
  - `IndexPrefixInfo` struct for QueryPlanner compound awareness
- **Explicit Collection Existence Checks**: `get_collection()` now returns error if collection doesn't exist
  - Prevents typos from creating empty collections (e.g., `find("uusers")`)
  - Insert operations still create collections implicitly (MongoDB-compatible)
  - New `CollectionNotFound` error type propagates through MCP layer

### Changed
- **Performance Optimization**: `get_collection()` now uses READ locks only
  - Hot path reduced from 4 locks (incl. WRITE) to 2 READ locks
  - New `with_shared_indexes_readonly()` method for existing collections
  - Significantly reduces lock contention under high concurrency
  - Storage WRITE lock no longer needed for read operations

### Fixed
- **MCP `collection_create` tool**: Now actually creates the collection
  - Previously returned success without performing any operation
  - Root cause: tool handler was a no-op, relying on implicit creation that never happened

### Removed
- **FileStorage**: Removed deprecated wrapper around StorageEngine
  - Was redundant layer with no added functionality
  - Use `StorageEngine` directly instead

## [1.0.5] - 2025-12-06

### Added
- **Fuzzy Text Search**: New `$fuzzy` query operator with multiple algorithms
  - Jaro-Winkler (default, fastest)
  - Levenshtein (most accurate)
  - Damerau-Levenshtein (best for typos/OCR)
  - Configurable similarity threshold (0.0-1.0)
- **Fuzzy Indexes**: `create_fuzzy_index()` for optimized fuzzy searches
  - Accelerates `$fuzzy` queries with pre-computed similarity
  - Supports all three algorithms
  - Configurable threshold per index
- **Pagination Enhancement**: `include_total` parameter for FindOptions
  - Returns total document count alongside results
  - Enables "Showing 1-10 of 100 results" UI patterns
- **MCP Tools**: New fuzzy search tools
  - `fuzzy_search` - Execute fuzzy text queries
  - `index_create_fuzzy` - Create fuzzy text indexes
- **MCP Server Improvements**
  - Configurable max body size with human-readable format
  - `-Update` switch for easy service updates (Windows)
  - Improved Windows install experience
  - CRLF to LF normalization in config parsing

### Fixed
- Windows configuration file line ending issues

## [0.3.0] - 2025-11-26

### Added
- **C# Bindings**: Complete .NET bindings with MongoDB-like API
  - NuGet package support
  - Cursor/Streaming API for large datasets
  - Collection-level transaction support
  - Schema validation
  - Logging API
- **Nested Documents**: Full dot notation support
  - Query nested fields: `{"address.city": "NYC"}`
  - Update nested fields with all operators
  - Index nested fields for fast lookups
- **Array Operations**: MongoDB-style array element matching
  - `$size` operator for array length queries
  - Array element queries with dot notation
- **MCP Server**: Model Context Protocol integration
  - DOCJL document editing support
  - 15+ prompts for AI-assisted operations
  - Resources and tools endpoints
- **Testing Infrastructure**
  - 5-hour fuzzing corpus (~367M iterations)
  - Chaos testing framework
  - 140+ C# tests
  - 31 nested document tests
- **In-Memory Mode**: `DatabaseCore::open_memory()` for testing

### Fixed
- Integer overflow in `$sum` aggregation
- `$inc` now creates non-existent fields
- Dot notation for nested field indexes on persistence reload
- UTF-8 character preservation in MCP bridge

### Changed
- Modularized `collection_core` module structure
- Improved documentation with dot notation examples

## [0.2.0] - 2025-11-10

### Added
- **Query Operators**: Complete MongoDB-compatible query system
  - Comparison: `$eq`, `$ne`, `$gt`, `$gte`, `$lt`, `$lte`, `$in`, `$nin`
  - Logical: `$and`, `$or`, `$not`, `$nor`
  - Element: `$exists`, `$type`
  - Array: `$all`, `$elemMatch`
  - Regex: `$regex`
- **Update Operators**
  - `$set`, `$unset`, `$inc`
  - `$push`, `$pull`, `$addToSet`, `$pop`
- **Aggregation Pipeline**
  - Stages: `$match`, `$group`, `$project`, `$sort`, `$limit`, `$skip`
  - Accumulators: `$sum`, `$avg`, `$min`, `$max`, `$first`, `$last`
- **B+ Tree Indexing**
  - Unique and non-unique indexes
  - Compound indexes
  - Query optimizer with explain()
- **FindOptions**: Projection, sort, limit, skip
- **Transactions**: ACD (Atomicity, Consistency, Durability) with WAL
- **Durability Modes**: Safe, Batch, Unsafe
- **JSON Schema Validation**
- **Query Cache**: LRU cache for repeated queries
- **Python Bindings**: Complete PyO3-based Python API

### Changed
- Strategy pattern for query operators (83% complexity reduction)
- Improved storage engine with compaction support

## [0.1.0] - 2025-11-01

### Added
- Initial release
- Core CRUD operations: `insert_one`, `insert_many`, `find`, `find_one`, `update_one`, `update_many`, `delete_one`, `delete_many`
- Append-only storage engine
- Document catalog with offset tracking
- Basic query matching
- WAL (Write-Ahead Log) for crash recovery
- MIT License

[Unreleased]: https://github.com/petitan/IronBase/compare/v1.0.55...HEAD
[1.0.5]: https://github.com/petitan/IronBase/compare/v0.3.0...v1.0.5
[0.3.0]: https://github.com/petitan/IronBase/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/petitan/IronBase/releases/tag/v0.2.0
[0.1.0]: https://github.com/petitan/IronBase/releases/tag/v0.1.0
