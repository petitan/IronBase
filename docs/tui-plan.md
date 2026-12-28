<!-- A Tuti TUI (ironbase-tui) teljes javítási és átépítési terve. Eredetileg plan-mode fájl volt;
     a repóba került, hogy konténercsere után is megmaradjon. A fázisok állapotát lásd lent. -->

# Tuti TUI – teljes javítás és átépítés terve

## Fázisok állapota (2026-12-26)

| Fázis | Állapot |
|---|---|
| 0–5. | kész |
| 6. | kész: 6a (#293), 6b (#294), 6c (#295), 6d (#297), 6e (#298), 6f (#299), 6h (#308), 6i (#310), 6j rendezett export kulcslapokkal (#313; a pontos megoldás szerveroldali kurzor: #312), 6k (#314), 6l (#315), 6m (#316); nyitott: 6g ACL/listener/script/RAG (#300, másik munkamenet viszi) |
| 7. | kész: 7a (#317), 7b (#319), 7c (#321), 7d (#323), 7e (#326), 7f (#327), 7g (#328), 7h (#329), 7i (#330), 7j (#331), 7k (#332), 7l (#333), 7m (#335), 7n (#336), 7o (#337), 7p (#339) |
| 8. | PR-ban: README (EN + HU) a billentyűtáblából generált listával (`readme_keys.rs` teszt), `PLAN_ACL_UPDATE.md` törölve (megvalósult), `release.yml` kiadási jegyzetének TUI-használata, `CLAUDE.md` TUI-szakasz |

Közben javítva: auto-embed pontozott mezők (#296 → #301).

## Kontextus

A `ironbase-tui/` (csomag: `tuti-tui`, kb. 20 ezer sor Rust, ratatui 0.28) 2026 februárja óta érdemben nem
változott, miközben az MCP szerver v1.0.656-ig fejlődött. Tíz párhuzamos review (kódolvasás + élő tmux-próba
valódi szerver ellen) eredménye:

- **Adatvesztést okozó hibák:** egy `d` megerősítés nélkül indexet dob (az `_id` indexet is), a `Shift+P`
  felülírja az ACL-t, a kijelölés sorszám alapú (rossz dokumentum/kollekció törölhető), a szerkesztés
  elavult vektort hagy, az export nem követi a szűrőt.
- **A képernyő mást mutat, mint ami igaz:** minden oldal utolsó sora láthatatlan, 9 válaszformátum-eltérés
  0-t/„?"-et mutat, az explain mindig „Unknown", a számlálók tévesek.
- **Szerkezet:** `main.rs` 3281 sor billentyűkezelő, `App` 43 mezős gyűjtőobjektum, minden hálózati hívás
  blokkolja a felületet, nincs közös widget (26 eseti szövegbevitel), a `db.rs` üres áteresztő réteg,
  crate-szintű `allow(dead_code)`, 12 teszt.
- **Lemaradás:** a szerver 87 tooljából 24-nek nincs felülete, a szűrő a 25 operátorból 10-et ismer.

**Cél:** helyes, kényelmes, a szerver teljes képességét lefedő TUI, tesztelhető szerkezettel.

**A tulajdonos döntései (2026-11-13):**
1. Közös típus-crate a szerverrel (`ironbase-mcp-types`), a hálózati formátum változatlan.
2. Kétnyelvű felület (ékezetes magyar + angol) nyelvi réteggel.
3. Egységes új billentyűkiosztás, központi táblából; a régi billentyűk aliasként maradnak, ahol nem ütköznek.
4. Teljes szerverlefedettség (mind a 24 hiányzó tool).

## Állapot (2026-11-13)

- **0. fázis: mergelve** – petitan/IronBase#252 (`1fb193f`, 0.3.459 / 1.0.657). TUI-tesztek 12 → 53.
- **1a fázis: kész, PR-ban** – petitan/IronBase#253 (0.3.460 / 1.0.658): lib/bin szétválasztás
  (`main.rs` 3291 → 304 sor, `src/handlers/`), holt kód törlése, `crate::testing` ál-szerver, tesztek
  53 → 112. A CI-futás a `369267f` commiton lezárult. **Következő lépés:** az állapot ellenőrzése
  (mergeable + minden check zöld) → merge → ág vissza a masterre → **1b fázis** (ratatui 0.30,
  crossterm 0.29, `ratatui::init/restore`, `tracing` fájlba).
- **1a fázis: mergelve** – petitan/IronBase#253 (`04f6b17`).
- **1b fázis: PR-ban** – petitan/IronBase#254 (0.3.461 / 1.0.659): ratatui 0.30, crossterm 0.29,
  `try_init`/`try_restore`, TTY-ellenőrzés, fájlnapló (`src/logging.rs`, `--log-file`, `TUTI_TUI_LOG`),
  124 teszt. A Sourcery 12 megjegyzést tett; **következő lépés ezek feldolgozása** (mind
  `ironbase-tui/src/logging.rs`, `mcp/client.rs`, `app.rs`, `main.rs`), minden tételnél előbb ellenőrzés
  teszttel, utána javítás vagy indokolt válasz a szálon:

  | # | Megjegyzés | Tervezett kezelés |
  |---|---|---|
  | 1 | URL útvonalában/lekérdezésében lévő hitelesítő adat a naplóban (magas) | A naplózott szövegben az URL-ek lekérdezési része maszkolva (`?***`); az útvonalból nem ismerhető fel titok – ezt a válaszban jelzem |
  | 2 | `access_token`, `client_secret`, `apiKey` mezők nem maszkolódnak | Normalizált névillesztés (kisbetű, `_`/`-` nélkül; tartalmaz: password/secret/token/authorization/apikey, vagy `key`-re végződik) |
  | 3 | Forgatott napló megtartja a tágabb jogosultságot | Jogosultság szűkítése az átnevezés ELŐTT |
  | 4 | A szerver által visszaküldött kulcs a hibaszövegben | Az ismert titkok (konfigurált API-kulcs, `IRONBASE_ADMIN_KEY`) értékének maszkolása minden naplózott szövegben |
  | 5 | Újsor a távoli hibaszövegben → hamis naplósor | Vezérlőkarakterek escape-elése a naplózott távoli szövegben |
  | 6 | Sikertelen terminál-inicializálásnál a mentett `last_db_path` elvész | Ellenőrzés; ha igaz: a munkamenet elindulása előtt nincs konfiguráció-mentés |
  | 7 | Hosszú munkamenetben a napló korlátlanul nő | Méretszámláló író: futás közben is forgat a korlátnál |
  | 8 | Két folyamat egyidejű forgatása | Részben: a sikertelen átnevezés nem tiltja le a naplózást (hozzáfűzéssel folytat); zárolás nem lesz – indokolt válasz |
  | 9 | Windows: átnevezés létező `.log.1` fölé hibázik | Ellenőrzés: a Rust `fs::rename` Windowson lecseréli a célfájlt (`MOVEFILE_REPLACE_EXISTING`) – várhatóan téves, indokolt válasz; a 8. pont tűrése úgyis fedi |
  | 10 | `--log-file tuti.log` (szülő nélküli relatív név) hibázik | Ellenőrzés teszttel (`create_dir_all("")` a std-ben `Ok`); ha hibázik, üres szülőnél kihagyni |
  | 11 | A modalok saját hibaállapota nem kerül a naplóba | Most nem (a modalhibák 20+ helyen közvetlen értékadások; a 4. fázis egységesíti) – a CHANGELOG szövegét pontosítom, indokolt válasz |
  | 12 | A script `success: false` eredménye „ok"-ként naplózódik | Alkalmazásszintű hiba naplózása a `run_script_async`-ben |

  **Kész (2026-11-14):** a 12 megjegyzés feldolgozva a `b8fcd78` commitban (7 javítva, 3 bizonyítékkal
  cáfolva, 2 részben), mind a 12 szálon válasz; tesztek 124 → 137. A CI-futás a `b8fcd78`-on lezárult.
  **Következő lépés (jóváhagyás után):** a #254 állapotának ellenőrzése (mergeable, minden check zöld,
  nincs új megjegyzés) → merge → ág vissza a masterre → **2. fázis** első PR-ja: az
  `ironbase-mcp-types` crate váza + a szerver `tools/params.rs` és `tools/defaults.rs` átköltöztetése
  re-exporttal (hálózati formátum változatlan, aranyminta-tesztekkel), szerver-verzióemeléssel.
- **1b fázis: mergelve** – petitan/IronBase#254 (`d07e412`). Az 1. fázis teljes.
- **2a fázis: PR-ban** – petitan/IronBase#255 (0.3.462 / 1.0.660): `ironbase-mcp-types` crate (72
  argumentumstruktúra `Serialize`-zal, `defaults`, `Tool` trait + 74 jelölő), a szerver re-exportál,
  aranyminta-teszt (239 eset). A Sourcery 3 megjegyzése feldolgozva az `50c3714` commitban (verzió,
  `IndexListParams.index_type`), a `validate` trait indokolt válasszal maradt; mind a 3 szálon válasz.
  **Következő lépés (jóváhagyás után):** a CI ellenőrzése az `50c3714` commiton → merge → ág vissza a
  masterre → **2b**: típusos válaszok az első toolcsoportra + a TUI kliens átállítása.
  - **2b terv:** (1) a TUI ma ténylegesen hívott 63 tooljából az olvasó toolok válaszstruktúrái
    (`collection_list`, `find`, `count`, `index_list`, `index_stats`, `explain`, `db_stats`), a szerver
    ezekből építi a választ; aranyminta-teszt a válasz-JSON-ra a csere ELŐTT rögzítve. (2) TUI:
    `McpClient::call::<T>()`, a `db.rs` érintett metódusai és a kézi `.get()`-ek megszűnnek ezekre a
    toolokra; a `crate::testing` ál-szerver típusos válaszokat ad. (3) Következő PR-ok ugyanígy:
    írás (insert/update/delete), index/vektor/fulltext, RAG/embed/jobok, ACL/listener/API-kulcs, script.
    A 9 ismert formátumeltérés a megfelelő csoport PR-jában szűnik meg, teszttel.
  - Tanulság: verziócserénél tartalomra illeszteni (`^version = "…"`), nem sorszámra, és az eredményt
    ellenőrizni.
- **2b–2h: mergelve** (#256–#266, 0.3.473 / 1.0.671): minden TUI-ból hívott tool típusos
  (`db.call::<T>()`), a kézi `client.rs`/`db.rs` tool-metódusok megszűntek; válasz-aranyminta 453 eset.
- **2i: mergelve** (#267, 0.3.474): stdio azonosító-párosítás, HTTP 5xx JSON-RPC hibatörzs,
  `-32002` újrainicializálás. A strukturált `McpError` és a képességfelderítés fogyasztóval együtt
  jön (6./7. fázis). **A 2. fázis kész. Következő: 3. fázis** (widgetek, i18n, keymap).
- **3b: mergelve** (#269, 0.3.477 / 1.0.672): export, index, fulltext a TextInput-on + motorjavítás
  (multikey jelző tartós; pbt_crash_recovery találta). Következő: 3c – filter, vector, RAG, ACL, listener,
  API-kulcs, script egysoros mezői.
- **3a: mergelve** (#268, 0.3.475): `widgets::TextInput`; database path, new collection, search átállítva.
  Hátra: a többi mező átállítása, utána bracketed paste (`EnableBracketedPaste` + `Event::Paste` a fókuszált
  mezőbe `insert_str`-rel, a kollekciónév-szűrővel együtt) – addig NEM kapcsolható be.
- **3c–3g: mergelve** (#270–#274, 0.3.478–0.3.482): minden egysoros mező a `TextInput`-on (filter, RAG,
  script, ACL, listener, API-kulcs, vector), `render_labeled` / `render_with_placeholder`; saját
  `widgets::TextArea` (a sorai `TextInput`-ok; a `ratatui-textarea` nem tud tokenszintű Rhai-kiemelést) a
  dokumentum-, lekérdezés-, script- és RAG-tartalom-szerkesztőhöz. Tesztkörnyezet: folyamatszintű
  `Interest::sometimes()` subscriber a naplótesztekhez (callsite-cache verseny).
- **3h: PR-ban** (#275, 0.3.483): bracketed paste, `widgets::Input` (Key | Paste) egyetlen belépési pont,
  fókuszfeltételek az állapotokban, `push_digits`. **Következő:** nyelvi réteg (i18n), billentyűkiosztás, téma.
- Az 1a közben talált, későbbre hagyott hibák: szűrő `nan`/`inf` → `null` és `007` → 7; escape nélküli
  `$regex`; a rollback sikerüzenetét a `load_script` törli; sikeres `db_open` + hibás `collection_list`
  után a régi kollekciólista marad; állapotsor-csonkítás; szűrő melletti frissítés után „0 docs";
  üres script-tag; Home/End a dokumentumszerkesztőben. (6. fázis.)
- A 0. fázisból a későbbi fázisokra maradt: stdio módban az adatbázisváltás nem veszi figyelembe a
  `--server` kapcsolót; a clap súgója `ironbase-tui` nevet ír; a billentyűkezelők és a megerősítés utáni
  végrehajtás (vektorindex, rollback, RAG) egységtesztje (1. fázis után); oldalszámláló egy sor görgetés
  után; üres sorok a terminál megnövelésekor; záró perjeles export-útvonal.
- *(Történeti megjegyzés a 0. fázis utáni állapotból; a fázisok aktuális állapotát a dokumentum elején lévő táblázat mutatja.)*

## Munkamód

- Fázisonként egy vagy több PR a `claude/sharp-cannon-e7ygcr` ágon, egymás után (merge → ág vissza a masterre).
- Minden kód-PR: verzióemelés (`Cargo.toml` 0.3.X; szervert érintőnél `mcp-server/Cargo.toml` 1.0.XX) + CHANGELOG.
- Minden hibajavításhoz regressziós teszt, ami a javítás nélkül bukik.
- A 0–5. fázis viselkedésőrző, kivéve a kifejezetten felsorolt javításokat.
- A részletes megállapítások (fájl:sor) a review-jelentésekben vannak; megvalósításkor minden tételnél
  újraellenőrzöm a root cause-t, mert a jelentések nagy része futtatás nélküli olvasás.

## 0. fázis – Azonnali biztonsági javítások (1 PR, refaktor nélkül)

Cél: a mai kód ne tudjon adatot veszteni. Minimális, célzott módosítások.

| Javítás | Hely |
|---|---|
| Megerősítés indexdobásra (B+ tree, HNSW), script-rollbackre, auto-embed tiltásra, cache-ürítésre, job-megszakításra; a meglévő `modals/confirm.rs` használatával | `main.rs:1727, 2210, 2615, 3171, 3202, 3238` |
| Script-megerősítés alapértelmezése „Mégse", Enter nem pusztít | `main.rs:2042` |
| Az `_id` index nem dobható: a TUI nem kínálja fel; **szerveroldalon** root cause vizsgálat, hogy az `index_drop` miért engedi (MongoDB elutasítja) – javítás a motorban/szerveren | `mcp-server/src/tools/index.rs`, `ironbase-core/src/index/manager.rs` |
| `Shift+P`: az ACL betöltése szerkesztés előtt (`acl_get` válaszformátum javításával) | `main.rs:445-458`, `modals/acl.rs:371`, `mcp/client.rs:836` |
| Lapméret = ténylegesen kirajzolt sorok száma (az utolsó sor látszik) | `app.rs:229-236`, `panes/documents.rs:87` |
| Kollekciólista rendezése; kijelölés név szerinti visszakeresése frissítés után | `db.rs:79-86`, `app.rs:1132-1143` |
| Sikertelen dokumentumfrissítés: lista ürítése + hiba, nem a régi kollekció adatai | `app.rs:1238…1539` |
| A megerősítő ablak kiírja a kollekció nevét | `modals/confirm.rs:64` |
| Export az aktív szűrőt és rendezést követi; ideiglenes fájlba ír, a végén átnevez | `app.rs:2017-2165` |
| `j`/`k` és `n`/`N` nem nyelődik el szövegmezőben; `Shift+J/C` export-gyorsbillentyű ki | `main.rs:1501, 1609, 1824, 2787` |
| Pánikok: bájtkurzor az útvonalmezőben; alulcsordulás kis terminálon | `state/database.rs:38-77`, `panes/collections.rs:56`, `modals/query.rs:112` |
| Stdio leállítás: stdin lezárása → várakozás → csak utána kill | `mcp/transport.rs:203-220` |
| CLI-ből kapott kulcs/`--insecure`/`--url` nem íródik a konfigurációba; `config.toml` 0600; hibás TOML nem íródik felül | `main.rs:92-106, 198-200`, `config.rs:116-136` |
| Beragadó hiba: sikeres művelet törli a hibát | `ui/renderer.rs:238`, `app.rs` `set_status` |
| Egérrögzítés kikapcsolása (nincs egérkezelés) | `main.rs:120` |
| README/súgó: `Shift+D` = kollekciótörlés, csomagnév `tuti-tui`, valós témák | `README.md`, `docs/README_HU.md`, `modals/help.rs` |

## 1. fázis – Alapozás és tesztkörnyezet (1–2 PR)

- **lib/bin szétválasztás:** `src/lib.rs` + vékony `main.rs`; integrációs tesztek elérik a kódot.
- **Higiénia:** a `main.rs:8-9` crate-szintű `allow`-k törlése, a 34 előjövő figyelmeztetés javítása
  (holt kód ki), `rhai` függőség ki, elavult `ironbase-tui/Cargo.lock` ki, nem használt `Config` mezők
  (`anthropic_api_key`, `recipes_dir`) ki.
- **Függőségek:** ratatui 0.28 → 0.30, crossterm 0.28 → 0.29 együtt; `ratatui::init/restore`.
- **Tesztszeglet:** `McpClient::with_transport(Arc<dyn Transport>)` (a `trait Transport` már létezik,
  `mcp/transport.rs:17`), memóriabeli mock szerver; `TestBackend` + `insta` pillanatkép-tesztek a
  `render_ui(f, &App)`-ra (`ui/renderer.rs:10`); eseményforrás-trait a `run_app` köré.
- **Napló:** `tracing` fájlba (a képernyőre semmi).
- Tesztek a tiszta állapotlogikára: `state/filter.rs`, `state/script.rs`, `state/query.rs`.

## 2. fázis – Közös típus-crate és típusos kliens (több PR, toolcsoportonként)

- **Új workspace-tag: `ironbase-mcp-types`.** `trait Tool { const NAME; type Args; type Resp; }`,
  toolonként `Args` (Serialize + Deserialize) és `Resp` struktúra.
  - Kiindulás: a szerver meglévő `mcp-server/src/tools/params.rs` (58 struktúra) és `tools/defaults.rs`
    átköltöztetése; a szerver innen re-exportál.
  - A válaszok ma eseti `json!`; toolcsoportonként átírás `Resp` struktúrára
    (`tools/crud.rs`, `index.rs`, `vector.rs`, `rag.rs`, `embedding.rs`, `auto_embed.rs`, `jobs.rs`,
    `acl.rs`, `listener.rs`, `script.rs`, `admin.rs`, `collection.rs`).
  - **A hálózati formátum nem változhat:** előbb aranyminta-teszt rögzíti a mai JSON-t, az átírás után
    ugyanannak kell kijönnie. A szerver `test_tool_count` tesztje kiegészül: definíció ↔ típus egyezés.
- **TUI kliens:** egyetlen `call::<T>(args) -> Result<T::Resp, McpError>`; a `db.rs` megszűnik,
  a `mcp/client.rs` kézi JSON-kiszedése megszűnik; szigorú deszerializálás (`unwrap_or(0)` nincs).
- **Hibák:** strukturált `McpError` (`AccessDenied`, `LocalhostOnly`, `Auth`, `Tool{code}`, `Timeout`,
  `NotInitialized`, `Transport`), a `[Error N]` előtag és az 504/500 törzs feldolgozásával.
- **Protokoll:** újrainicializálás `-32002`-re; stdio válasz–kérés azonosító-párosítás és egyetlen kérészár;
  toolonkénti időkorlát a szerverhez igazítva; képességfelderítés (`initialize` + `tools/list`) az
  URL-találgatás helyett (`state/types.rs:74-90` megszűnik); `server_info` a közös klienst használja.
- Ezzel megszűnik a 9 formátumeltérés és az explain „Unknown" hibája.

## 3. fázis – Widgetek, nyelvi réteg, billentyűkiosztás (2–3 PR)

- **Widgetek (`src/widgets/`):** `TextInput`, `TextArea` (a `ratatui-textarea` crate-re építve, ha a
  választott ratatui-verzióval kompatibilis – megvalósításkor ellenőrzöm; különben saját, `unicode-width`-del),
  `SelectList`/`Table` (`ListState`/`TableState` + `Scrollbar`), `Form` (típusos mezők, közös Tab-kezelés,
  validáció), `Dialog` (minimális méret, „túl kicsi a terminál" képernyő), `Confirm` (alapból Mégse,
  megnevezi a célt, kollekciótörlésnél a név begépelése), `HintBar`, `StatusLine`/`Toast`, `Spinner`.
  Valódi kurzor (`Frame::set_cursor_position`), readline-billentyűk, beillesztés (`Event::Paste`).
- **Nyelvi réteg:** `src/i18n/` – kulcs-enum → szöveg, `hu.rs` (ékezetes) és `en.rs`; `language` mező a
  konfigurációban (alapérték a rendszer nyelve, visszaesés: angol). Fordítási teszt: minden kulcs mindkét
  nyelven megvan. Nincs nehéz külső crate.
- **Központi kiosztás:** `src/keymap.rs` – egy tábla (kontextus, billentyű, akció, leírás-kulcs), ebből
  dolgozik a kezelő, a parancssáv és a súgó (a súgó így nem tud elcsúszni). Szabály: szövegmező
  fókuszánál minden nyomtatható billentyű a mezőé. Egységes kiosztás a konvenció-review javaslata szerint
  (Enter = belépés, Esc = vissza, `y` = másolás mindenhol, `r` = frissítés mindenhol, `d` = törlés +
  megerősítés, `D` = kollekciótörlés névbegépeléssel, Ctrl+D/U, `h`/`l`, Ctrl+L, `!` = hibarészlet),
  a régi billentyűk aliasként, ahol nem ütköznek. Shift-betűk karakterre illesztve (CapsLock-biztos).
- **Téma:** a `muted`/`secondary`/`warning` színek kontrasztja 4,5:1 fölé (`theme.rs`); kijelölés
  jelölővel is, nem csak színnel; `NO_COLOR` támogatás.

## 4. fázis – Szerkezet: komponensek (sok kis PR)

Célszerkezet:
```
src/main.rs        CLI + terminálőr
src/runtime.rs     eseményhurok
src/action.rs      Action, Effect
src/backend/       trait Backend (típusos), mcp.rs, mock.rs
src/components/    browser/{collections,documents,detail}, modals/<név>.rs (állapot + billentyűk + render)
src/widgets/  src/i18n/  src/keymap.rs
src/services/      clipboard, export, keyfile, update_check
src/session.rs     kapcsolat + képességek (egyetlen jogosultság-forrás)
src/view_query.rs  ViewQuery {collection, filter, sort} – lista, számláló, export közös forrása
```
- `trait Component { handle_key → Vec<Action>; update(Msg); render(&self) }`; a modal saját értékként
  él (megnyitás/bezárás = létrehozás/eldobás), az `App` 17 modalállapot-mezője megszűnik.
- Sorrend: előbb a 13 egyszerű modal (new_collection, database, export, confirm, error, help, update,
  server_info, actions, search, fulltext, insert, index), aztán api_key, listener, vector, query, végül
  acl, rag, script, filter.
- **Kikényszerített invariánsok:** kijelölés név/`_id` szerint; lekért sorok = kirajzolt sorok;
  dokumentumváltás nullázza a részletpanel görgetését és találatait; frissítési hiba nem hagy kevert állapotot.

## 5. fázis – Aszinkron futtatás (1–2 PR)

- `EventStream` + `tokio::select!` (billentyű, feladat-eredmény, óraütés); a kezelő `Effect`-et ad vissza,
  a futtató `tokio::spawn`-olja kérésazonosítóval, az eredmény `Msg`-ként jön vissza, az elavult eldobódik.
- Látható betöltésjelző, Esc megszakít (`notifications/cancelled` a szervernek), a felület nem fagy.
- Hosszú műveletek (index-létrehozás, compact, embed) job-figyelővel.

## 6. fázis – Funkciólogika helyesen (több PR, területenként)

- **Dokumentumlista:** tartalomhoz igazodó oszlopszélesség, csonkítás jelzéssel, stabil oszlopok;
  rendezett lapozásnál `_id` döntetlen-feloldó a rendezésben; helyes oldalszámláló és összesítők
  („ismeretlen", amíg nincs betöltve).
- **Részletpanel:** korlátos görgetés, pozíciójelző, találatra ugrás a tördelt szövegen; base64-felismerés
  szigorítása (`base64_detect.rs`).
- **Szűrőépítő:** értéktípus-választó (szöveg/szám/logikai/null/nyers JSON), natív
  `$contains`/`$startsWith`/`$endsWith`, mind a 25 operátor, VAGY-csoportok; pontos mezőnév elsőbbsége a
  javaslatokkal szemben; séma a szerver `schema_get`-jéből; rendezés feltétel nélkül is.
- **Szerkesztés:** friss betöltés mentés előtt, mezőszintű különbség (`$set`/`$unset`), szerver által
  kezelt mezők (`*_embedding`, `*_source_hash`) kihagyása, ütközésjelzés; kilépés módosítással megerősítést kér.
- **Export:** kulcs alapú lapozás, helyes CSV (teljes fejléc, idézőjelezés), haladásjelző, megszakítható.
- **ACL:** a szerver teljes modellje (`anyone`, tiltó szabály, `*` szerkeszthető), körbejárás-teszt a
  szerver minden szabályváltozatára; nincs helykitöltő érték mentése.
- **Listener:** tanúsítvány- és kulcsmezők, felülírás-figyelmeztetés, figyelmeztetés a saját kapcsolat tiltására.
- **Script:** külön mentés és futtatás, sikertelen mentés után nincs futtatás, átnevezés/új verzió egyértelmű.
- **RAG/embed:** valós paraméterek (modell, szolgáltató, mezők, `doc_id`, `context_fields`, `text_fields`),
  a szerver `warning`/`backfill_job_id` megjelenítése, csonkítási jelzők (`trimmed` stb.), elavult
  `search_mode`/`rrf_k` vezérlők ki.
- **Kapcsolat:** kapcsolódási képernyő érthető hibával, URL/kulcs váltása alkalmazáson belül;
  adatbázisváltás HTTP-n figyelmeztet (minden kliensre hat); admin-kulcs nem megy nem-loopback szerverre.
- **CLI-konvenciók:** flag > környezet > konfiguráció > alapérték; TTY-ellenőrzés; értelmes kilépési kódok;
  `--config`, `--no-save`, `--theme`, `--lang`; új kulcs nem marad `new_key.txt`-ben.

## 7. fázis – Teljes szerverlefedettség (több PR, csoportonként)

| Csoport | Toolok |
|---|---|
| Lekérdezés | `aggregate` (pipeline-szerkesztő sablonokkal), `distinct`, projekció, `find_with_hint`, `include_total` |
| Tömeges írás | `update_many`, `delete_many`, `insert_many`, upsert – kötelező előnézet (érintett darabszám) + megerősítés |
| Karbantartás | `db_compact`, `db_checkpoint`, jobok figyelése |
| Kollekció/séma | `collection_rename`, `schema_get`, `schema_set` |
| Tranzakciók | a 7 `transaction_*` tool – munkamenet-jelző a fejlécben, commit/rollback |
| Keresés | fulltext `fields`/`mode`/`match_scope`/`highlight`/`min_score`, `fulltext_analyze`; fuzzy index és `threshold`/`algorithm`; HNSW `m`/`max_vectors`; `rag_chunks_load`; `search` `filter`/`format`/`debug` |
| Auto-embed | `model`, `dimension`, `chunking`, `reembed_pending` és árnyék re-embed állapot |
| Script | `script_version_get`, `script_tags_add/remove`, `script_stats` |
| Admin | a 4 `admin_collection_*`, `acl_cleanup` |
| MCP | `resources/list`, `resources/read`, `prompts/get`, `ping` |

A távoli kapcsolaton nem engedélyezett toolok a képességfelderítés alapján szürkítve jelennek meg.

## 8. fázis – Dokumentáció és kiadás (1 PR, plusz fázisonként karbantartva)

README (HU + EN) a kiosztástáblából generált billentyűlistával; CHANGELOG pótlása; `PLAN_ACL_UPDATE.md`
lezárása; `release.yml` elavult megjegyzéseinek és a nem létező `--db` kapcsolónak a javítása;
`CLAUDE.md` TUI-szakasz.

## Ellenőrzés

- **Minden PR:** `cargo fmt --all`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `cargo test -p tuti-tui`; szervert érintőnél `cd mcp-server && cargo test` és `cargo test -p ironbase-core --features rag`.
- **Pillanatkép-tesztek** (`insta` + `TestBackend`) 120×36, 80×24 és 60×15 méretben, mindkét nyelven.
- **Mock-backend tesztek** minden írási útra: siker, elutasítás, hálózati hiba, elavult kijelölés.
- **Szerződésteszt:** a típus-crate aranyminta-tesztjei + egy stdio-futás a valódi `mcp-ironbase-server` ellen.
- **Élő forgatókönyv fázisonként:** a kézi próba megismétlése tmuxban valódi szerver ellen (ékezetes
  tesztadat, üres és nagy kollekció, mély dokumentum): első indítás hibás URL-lel/kulccsal, keresés,
  szűrés + rendezés, szerkesztés, törlés, beszúrás, szűrt export, index létrehozás/dobás, átméretezés
  2×1-ig, kilépés. A 0. fázis után külön ellenőrzés: az `_id` index nem dobható, az utolsó sor látszik,
  az export a szűrt halmazt írja.

## Nyitott, megvalósításkor ellenőrizendő pontok

- Az `_id` index dobhatósága szerveroldali hiba-e (root cause a 0. fázisban).
- A `ratatui-textarea` kompatibilitása a ratatui 0.30-cal.
- AltGr-karakterek Windows alatt (a review csak valószínűsítette).
- A szűrt vektorkereséshez kell-e új szerverparaméter, vagy a `search` `filter` elég (ha új paraméter
  kell, az additív API-bővítés – a delegált döntés szabálya szerint kezelem).
- A távoli `script_run`/`acl_list` tényleges engedélyezése a szerver ACL-jében.
