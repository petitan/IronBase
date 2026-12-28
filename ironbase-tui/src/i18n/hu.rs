//! Hungarian texts

use super::{Messages, Op, ToolCategory};
use crate::keymap::{Action, Section};
use crate::state::admin::CollectionFlag;
use crate::state::filter::{FilterOperator, SortDirection, ValueType};
use crate::state::query::QueryTemplate;
use std::fmt::Display;

pub struct Hu;

impl Messages for Hu {
    fn header_db(&self, version: &str, db: &str, collections: usize, docs: usize) -> String {
        format!(" IronBase v{version} | {db} ({collections} kollekció, {docs} dokumentum) ")
    }
    fn pane_collections(&self) -> &'static str {
        "Kollekciók"
    }
    fn pane_documents(&self) -> &'static str {
        "Dokumentumok"
    }
    fn pane_detail(&self) -> &'static str {
        "Részletek"
    }

    fn cmd_panel(&self) -> &'static str {
        "Panel"
    }
    fn cmd_navigate(&self) -> &'static str {
        "Mozgás"
    }
    fn cmd_select(&self) -> &'static str {
        "Kiválasztás"
    }
    fn cmd_page(&self) -> &'static str {
        "Lapozás"
    }
    fn cmd_scroll(&self) -> &'static str {
        "Görgetés"
    }
    fn cmd_refresh(&self) -> &'static str {
        "Frissítés"
    }
    fn cmd_filter(&self) -> &'static str {
        "Szűrő"
    }
    fn cmd_search(&self) -> &'static str {
        "Keresés"
    }
    fn cmd_actions(&self) -> &'static str {
        "Műveletek"
    }
    fn cmd_edit(&self) -> &'static str {
        "Szerkesztés"
    }
    fn cmd_delete(&self) -> &'static str {
        "Törlés"
    }
    fn cmd_copy(&self) -> &'static str {
        "Másolás"
    }
    fn cmd_help(&self) -> &'static str {
        "Súgó"
    }
    fn cmd_quit(&self) -> &'static str {
        "Kilépés"
    }
    fn bar_error(&self, error: &str) -> String {
        format!(" Hiba: {error}")
    }
    fn bar_error_details(&self) -> &'static str {
        " Részletek"
    }

    fn collections_title(&self) -> &'static str {
        " Kollekciók "
    }
    fn no_collections(&self) -> &'static str {
        "Nincs kollekció"
    }
    fn indexes_title(&self) -> &'static str {
        " Indexek "
    }
    fn no_indexes(&self) -> &'static str {
        "Nincs index"
    }
    fn documents_title(&self, page: usize, pages: Option<usize>, filtered: bool) -> String {
        let filter = if filtered {
            " [SZŰRT – Esc: szűrő törlése]"
        } else {
            ""
        };
        let pages = pages.map_or("?".to_string(), |p| p.to_string());
        format!(" Dokumentumok (oldal: {page}/{pages}){filter} ")
    }
    fn no_documents(&self) -> &'static str {
        "Nincs dokumentum"
    }
    fn select_collection(&self) -> &'static str {
        "Válassz kollekciót"
    }
    fn detail_title(&self, matches: Option<(usize, usize)>) -> String {
        match matches {
            Some((current, total)) => format!(" Részletek [{current}/{total}] "),
            None => " Részletek ".to_string(),
        }
    }
    fn detail_position(&self, first: usize, last: usize, total: usize) -> String {
        format!(" {first}–{last}. sor / {total} ")
    }
    fn select_document(&self) -> &'static str {
        "Válassz dokumentumot"
    }

    fn no_database(&self) -> &'static str {
        "Nincs megnyitva adatbázis"
    }
    fn no_collection_selected(&self) -> &'static str {
        "Nincs kiválasztott kollekció"
    }
    fn no_document_selected(&self) -> &'static str {
        "Nincs kiválasztott dokumentum"
    }
    fn no_script_selected(&self) -> &'static str {
        "Nincs kiválasztott script"
    }
    fn no_version_selected(&self) -> &'static str {
        "Nincs kiválasztott verzió"
    }
    fn failed(&self, op: Op, error: &dyn Display) -> String {
        let op = match op {
            Op::Search => "Keresés",
            Op::Refresh => "Frissítés",
            Op::LoadDocuments => "A dokumentumok betöltése",
            Op::LoadSchema => "A séma betöltése",
            Op::LoadScripts => "A scriptlista betöltése",
            Op::LoadScript => "A script betöltése",
            Op::LoadHistory => "Az előzmények betöltése",
            Op::LoadScriptVersion => "A scriptverzió betöltése",
            Op::LoadJobs => "A jobok betöltése",
            Op::LoadStatistics => "A statisztika betöltése",
            Op::LoadIndexes => "Az indexek betöltése",
            Op::Save => "Mentés",
            Op::Delete => "Törlés",
            Op::Create => "Létrehozás",
            Op::Rollback => "Visszaállítás",
            Op::Insert => "Beszúrás",
            Op::Update => "Módosítás",
            Op::Query => "Lekérdezés",
            Op::Explain => "A lekérdezési terv",
            Op::Count => "Számlálás",
            Op::Filter => "Szűrés",
            Op::Analyze => "Az indexelemzés",
            Op::Copy => "Másolás a vágólapra",
            Op::File => "Fájlművelet",
            Op::Write => "Írás",
            Op::Flush => "Lemezre írás",
            Op::LoadApiKeys => "Az API-kulcsok betöltése",
            Op::LoadAcl => "Az ACL betöltése",
            Op::LoadListeners => "A listenerek betöltése",
            Op::LoadModels => "A modellek betöltése",
            Op::LoadAutoEmbedStatus => "Az automatikus beágyazás állapotának betöltése",
            Op::LoadFulltextIndexes => "A fulltext indexek lekérdezése",
            Op::LoadFuzzyIndexes => "A fuzzy indexek lekérdezése",
            Op::LoadDocumentChunks => "A dokumentum darabjainak betöltése",
            Op::LoadCollections => "A kollekciók betöltése",
            Op::ReloadList => "A lista újratöltése",
            Op::Connect => "Csatlakozás",
            Op::CheckUpdate => "A frissítés ellenőrzése",
            Op::Rename => "Átnevezés",
            Op::Begin => "A tranzakció indítása",
            Op::Commit => "A commit",
            Op::Read => "Az olvasás",
            Op::SetFlags => "A jelző beállítása",
        };
        format!("{op} sikertelen: {error}")
    }
    fn error(&self, error: &dyn Display) -> String {
        format!("Hiba: {error}")
    }
    fn clipboard_unavailable(&self, error: &dyn Display) -> String {
        format!("A vágólap nem érhető el: {error}")
    }
    fn invalid_json(&self, error: &dyn Display) -> String {
        format!("Hibás JSON: {error}")
    }
    fn invalid_json_params(&self, error: &dyn Display) -> String {
        format!("Hibás JSON paraméterek: {error}")
    }
    fn name_required(&self) -> &'static str {
        "Név megadása kötelező"
    }
    fn field_name_required(&self) -> &'static str {
        "Mezőnév megadása kötelező"
    }
    fn file_path_required(&self) -> &'static str {
        "Fájlútvonal megadása kötelező"
    }
    fn invalid_path(&self, path: &str) -> String {
        format!("Érvénytelen útvonal: {path}")
    }
    fn theme_changed(&self, theme: &str) -> String {
        format!("Téma: {theme}")
    }
    fn copied(&self, preview: &str) -> String {
        format!("Vágólapra másolva: {preview}...")
    }

    fn no_matches(&self) -> &'static str {
        "Nincs találat"
    }
    fn match_count(&self, count: usize) -> String {
        format!("{count} találat")
    }
    fn match_count_with_hint(&self, count: usize) -> String {
        format!("{count} találat (n/N: következő/előző)")
    }
    fn match_position(&self, current: usize, total: usize) -> String {
        format!("Találat {current}/{total}")
    }
    fn filter_no_matches(&self, query: &str) -> String {
        format!("0 találat. Lekérdezés: {query}")
    }

    fn collection_exists(&self) -> &'static str {
        "Ez a kollekció már létezik"
    }
    fn collection_created(&self, name: &str) -> String {
        format!("Kollekció létrehozva: {name}")
    }
    fn collection_renamed(&self, from: &str, to: &str) -> String {
        format!("Kollekció átnevezve: {from} → {to}")
    }
    fn name_unchanged(&self) -> &'static str {
        "Az új név megegyezik a régivel"
    }
    fn collection_dropped(&self, name: &str) -> String {
        format!("Kollekció törölve: {name}")
    }
    fn document_deleted(&self) -> &'static str {
        "Dokumentum törölve"
    }
    fn document_not_found(&self) -> &'static str {
        "Dokumentum nem található"
    }
    fn document_unchanged(&self) -> &'static str {
        "Dokumentum változatlan (nincs módosítás)"
    }
    fn document_updated(&self) -> &'static str {
        "Dokumentum frissítve"
    }
    fn document_updated_vector_stale(&self, error: &dyn Display) -> String {
        format!("Dokumentum frissítve, de az újrabeágyazás hibázott (a vektor elavult): {error}")
    }
    fn document_inserted(&self, id: &dyn Display) -> String {
        format!("Dokumentum beszúrva, _id: {id}")
    }
    fn document_must_be_object(&self) -> &'static str {
        "A dokumentumnak objektumnak kell lennie"
    }
    fn document_id_missing(&self) -> &'static str {
        "Hiányzik az eredeti dokumentum _id-ja"
    }
    fn query_found(&self, count: usize, limit: Option<usize>) -> String {
        match limit {
            Some(limit) => format!("{count}+ dokumentum (korlát: {limit})"),
            None => format!("{count} dokumentum található"),
        }
    }
    fn query_plan_loaded(&self) -> &'static str {
        "Lekérdezési terv betöltve"
    }
    fn exported(&self, count: usize, filtered: bool, path: &str) -> String {
        let filtered = if filtered { " (szűrt)" } else { "" };
        format!("{count} dokumentum exportálva{filtered}: {path}")
    }
    fn nothing_to_export(&self) -> &'static str {
        "Nincs exportálandó dokumentum"
    }

    fn primary_index_not_droppable(&self, index: &str) -> String {
        format!("Az elsődleges _id index nem törölhető: {index}")
    }
    fn index_created(&self, fields: &str, compound: bool, flags: &str, name: &str) -> String {
        let kind = if compound {
            "Összetett index"
        } else {
            "Index"
        };
        format!("{kind}: {fields}{flags} létrehozva ({name})")
    }
    fn index_dropped(&self, name: &str) -> String {
        format!("Index törölve: {name}")
    }
    fn analyzing_indexes(&self) -> &'static str {
        "Indexek elemzése..."
    }
    fn index_statistics_refreshed(&self) -> &'static str {
        "Indexstatisztika frissítve"
    }
    fn vector_input_empty(&self) -> &'static str {
        "Nincs megadva vektor"
    }
    fn vector_empty(&self) -> &'static str {
        "A vektor üres"
    }
    fn invalid_vector(&self, error: &dyn Display) -> String {
        format!("Hibás vektor-JSON: {error}")
    }
    fn invalid_filter(&self, error: &dyn Display) -> String {
        format!("Hibás szűrő-JSON: {error}")
    }

    fn auto_embed_disabled(&self) -> &'static str {
        "Automatikus beágyazás kikapcsolva"
    }
    fn search_summary(
        &self,
        found: usize,
        over_budget: usize,
        without_body: usize,
        trimmed: bool,
    ) -> String {
        let found = format!("{found} találat");
        let mut left_out = Vec::new();
        if over_budget > 0 {
            left_out.push(format!("további {over_budget} a kontextuskereten felül"));
        }
        if without_body > 0 {
            left_out.push(format!("{without_body} szövegtörzs nélkül"));
        }
        if left_out.is_empty() && trimmed {
            left_out.push("rövidített szakaszok".to_string());
        }
        if left_out.is_empty() {
            found
        } else {
            format!("{found} (kimaradt: {})", left_out.join(", "))
        }
    }

    fn script_name_required(&self) -> &'static str {
        "Scriptnév megadása kötelező"
    }
    fn script_saved(&self, version: u32) -> String {
        format!("Script mentve (v{version})")
    }
    fn script_tags_saved(&self, version: u32) -> String {
        format!("Címkék mentve (marad a v{version}, nincs új verzió)")
    }
    fn script_deleted(&self, name: &str) -> String {
        format!("Script törölve: {name}")
    }
    fn script_rolled_back(&self, version: u32) -> String {
        format!("Visszaállítva, új verzió: v{version}")
    }
    fn unexpected_search_response(&self) -> &'static str {
        "A keresés nem a kért formában (dokumentumlistaként) válaszolt"
    }

    fn key_save(&self) -> &'static str {
        "Mentés"
    }
    fn key_cancel(&self) -> &'static str {
        "Mégse"
    }
    fn key_close(&self) -> &'static str {
        "Bezárás"
    }
    fn key_create(&self) -> &'static str {
        "Létrehozás"
    }
    fn key_rename(&self) -> &'static str {
        "Átnevezés"
    }
    fn key_search(&self) -> &'static str {
        "Keresés"
    }
    fn key_search_or_jump(&self) -> &'static str {
        "Keresés/ugrás"
    }
    fn key_format(&self) -> &'static str {
        "Formátum"
    }
    fn key_export(&self) -> &'static str {
        "Exportálás"
    }
    fn key_switch_mode(&self) -> &'static str {
        "Módváltás"
    }
    fn key_switch_field(&self) -> &'static str {
        "Mezőváltás"
    }
    fn key_navigate(&self) -> &'static str {
        "Navigáció"
    }
    fn key_indent(&self) -> &'static str {
        "2 szóköz"
    }
    fn label_error(&self) -> &'static str {
        "Hiba"
    }
    fn label_name(&self) -> &'static str {
        "Név"
    }
    fn label_file(&self) -> &'static str {
        "Fájl"
    }
    fn label_format(&self) -> &'static str {
        "Formátum"
    }
    fn label_path(&self) -> &'static str {
        "Útvonal"
    }
    fn label_mode(&self) -> &'static str {
        "Mód"
    }
    fn label_field(&self) -> &'static str {
        "Mező"
    }
    fn collection_label(&self, name: &str) -> String {
        format!("Kollekció: {name}")
    }
    fn error_details_title(&self) -> &'static str {
        "Hiba részletei"
    }
    fn error_scroll_hint(&self, current: usize, total: usize) -> String {
        format!("({current}/{total}) – ↑/↓: görgetés, Esc: bezárás")
    }
    fn esc_to_close(&self) -> &'static str {
        "Esc: bezárás"
    }
    fn new_collection_title(&self) -> &'static str {
        "Új kollekció"
    }
    fn rename_collection_title(&self, name: &str) -> String {
        format!("Kollekció átnevezése: {name}")
    }
    fn distinct_title(&self, collection: &str) -> String {
        format!("Egyedi értékek: {collection}")
    }
    fn distinct_filter(&self, filter: &str) -> String {
        format!("Szűrő: {filter}")
    }
    fn distinct_no_filter(&self) -> &'static str {
        "Szűrő nélkül: minden dokumentum"
    }
    fn distinct_hint(&self) -> &'static str {
        "Pontozott mezőnév is megadható (cím.város)"
    }
    fn bulk_title(&self, collection: &str) -> String {
        format!("Tömeges írás: {collection}")
    }
    fn bulk_op(&self, op: crate::state::BulkOp) -> &'static str {
        match op {
            crate::state::BulkOp::Update => "Módosítás (update_many)",
            crate::state::BulkOp::Delete => "Törlés (delete_many)",
            crate::state::BulkOp::Insert => "Beszúrás (insert_many)",
        }
    }
    fn bulk_hint(&self) -> &'static str {
        "A ^S előbb megszámolja az érintett dokumentumokat, és csak megerősítés után ír"
    }
    fn bulk_delete_hint(&self) -> &'static str {
        "A szűrőnek megfelelő összes dokumentum törlődik. Üres szűrő: a kollekció minden dokumentuma."
    }
    fn bulk_every_document(&self) -> &'static str {
        "(üres: minden dokumentum)"
    }
    fn bulk_nothing_matches(&self) -> &'static str {
        "Egy dokumentum sem felel meg a szűrőnek – nincs mit írni"
    }
    fn bulk_updated(&self, matched: u64, modified: u64) -> String {
        format!("{matched} dokumentum egyezett, {modified} módosult")
    }
    fn bulk_deleted(&self, count: u64) -> String {
        format!("{count} dokumentum törölve")
    }
    fn bulk_inserted(&self, count: usize) -> String {
        format!("{count} dokumentum beszúrva")
    }
    fn bulk_vector_stale(&self, error: &dyn Display) -> String {
        format!("Az írás megtörtént, de az újrabeágyazás hibázott (a vektorok elavultak): {error}")
    }
    fn confirm_bulk_title(&self) -> &'static str {
        "Tömeges írás megerősítése"
    }
    fn confirm_bulk_write(
        &self,
        collection: &str,
        write: &crate::state::BulkWrite,
        count: u64,
    ) -> String {
        use crate::state::BulkWrite;
        match write {
            BulkWrite::UpdateMany { .. } => {
                format!("{collection}: {count} dokumentum módosul (update_many).")
            }
            BulkWrite::Upsert { .. } if count == 0 => format!(
                "{collection}: egy dokumentum sem felel meg a szűrőnek, egy új dokumentum jön létre (upsert)."
            ),
            BulkWrite::Upsert { .. } => format!(
                "{collection}: {count} egyező dokumentumból csak az első módosul (update_one, upsert)."
            ),
            BulkWrite::DeleteMany { .. } => format!(
                "{collection}: {count} dokumentum törlődik (delete_many). Ez nem vonható vissza!"
            ),
            BulkWrite::InsertMany { .. } => {
                format!("{collection}: {count} dokumentum beszúrása (insert_many).")
            }
        }
    }
    fn key_preview(&self) -> &'static str {
        "Előnézet"
    }
    fn key_operation(&self) -> &'static str {
        "Művelet"
    }
    fn label_operation(&self) -> &'static str {
        "Művelet"
    }
    fn label_filter(&self) -> &'static str {
        "Szűrő"
    }
    fn label_update(&self) -> &'static str {
        "Módosítás"
    }
    fn label_documents(&self) -> &'static str {
        "Dokumentumok (JSON tömb)"
    }
    fn documents_must_be_array(&self) -> &'static str {
        "A dokumentumok nem üres JSON tömbben legyenek: [{...}, {...}]"
    }
    fn array_item_must_be_object(&self, position: usize) -> String {
        format!("A(z) {position}. elem nem JSON objektum")
    }
    fn schema_title(&self, collection: &str) -> String {
        format!("Séma: {collection}")
    }
    fn schema_hint(&self) -> &'static str {
        "Üres szöveg vagy null: a séma eltávolítása"
    }
    fn schema_conflict(&self) -> &'static str {
        "A sémát közben más is módosította – Ctrl+S újra: felülírás"
    }
    fn schema_saved(&self, collection: &str) -> String {
        format!("Séma mentve: {collection}")
    }
    fn schema_removed(&self, collection: &str) -> String {
        format!("Séma eltávolítva: {collection}")
    }
    fn collection_name_hint(&self) -> &'static str {
        "Adj meg egy nevet (a-z, 0-9, _, -)"
    }
    fn edit_document_title(&self) -> &'static str {
        "Dokumentum szerkesztése"
    }
    fn new_document_title(&self) -> &'static str {
        "Új dokumentum"
    }
    fn cursor_position(&self, line: usize, column: usize) -> String {
        format!("Sor: {line} Oszlop: {column}")
    }
    fn update_check_title(&self) -> &'static str {
        "Frissítés ellenőrzése [Esc: bezárás]"
    }
    fn checking_for_updates(&self) -> &'static str {
        "Frissítés ellenőrzése..."
    }
    fn current_version(&self) -> &'static str {
        "Jelenlegi verzió"
    }
    fn latest_version(&self) -> &'static str {
        "Legújabb verzió"
    }
    fn update_available(&self) -> &'static str {
        "Új verzió érhető el!"
    }
    fn update_instructions(&self) -> &'static str {
        "A frissítéshez futtasd PowerShellben:"
    }
    fn whats_new(&self) -> &'static str {
        "Újdonságok:"
    }
    fn up_to_date(&self) -> &'static str {
        "A legújabb verzió fut!"
    }
    fn export_title(&self) -> &'static str {
        "Exportálás"
    }
    fn export_collection_info(&self, collection: &str, count: usize, filtered: bool) -> String {
        {
            let filtered = if filtered { " – szűrt" } else { "" };
            format!("Kollekció: {collection} ({count} dokumentum{filtered})")
        }
    }
    fn press_enter_to_export(&self) -> &'static str {
        "Nyomd meg az Entert az exportáláshoz"
    }
    fn search_collections_title(&self) -> &'static str {
        "Kollekciók keresése"
    }
    fn search_document_title(&self) -> &'static str {
        "Keresés a dokumentumban"
    }
    fn type_collection_name(&self) -> &'static str {
        "Írj be egy kollekciónevet..."
    }
    fn type_search_text(&self) -> &'static str {
        "Írd be a keresett szöveget..."
    }
    fn collection_with_count(&self, name: &str, documents: usize) -> String {
        format!("{name} ({documents} dokumentum)")
    }
    fn start_typing_to_search(&self) -> &'static str {
        "Kezdj el gépelni a kereséshez"
    }
    fn document_match_help(&self, current: usize, total: usize) -> String {
        format!("Találat: {current}/{total}\n\n[n] Következő  [N] Előző\n[Esc] Bezárás (a találatok kijelölve maradnak)")
    }
    fn open_database_title(&self) -> &'static str {
        "Adatbázis megnyitása"
    }
    fn create_database_title(&self) -> &'static str {
        "Új adatbázis létrehozása"
    }
    fn mode_open(&self) -> &'static str {
        "Megnyitás"
    }
    fn mode_create(&self) -> &'static str {
        "Létrehozás"
    }
    fn open_database_info(&self) -> &'static str {
        "Add meg egy létező adatbázisfájl útvonalát."
    }
    fn create_database_info(&self) -> &'static str {
        "Add meg az új adatbázisfájl útvonalát.\nA fájl még nem létezhet!"
    }
    fn connecting(&self) -> &'static str {
        "Csatlakozás..."
    }
    fn open_database_tip(&self) -> &'static str {
        "Tipp: használj abszolút útvonalat (pl. /home/user/data.mlite)"
    }
    fn create_database_tip(&self) -> &'static str {
        "Tipp: a .mlite kiterjesztés ajánlott"
    }
    fn fulltext_title(&self) -> &'static str {
        "Teljes szöveges keresés"
    }
    fn no_fulltext_index(&self) -> &'static str {
        "Nincs fulltext index – előbb hozz létre egyet."
    }
    fn results_title(&self, count: usize, more: bool) -> String {
        {
            let more = if more { "+" } else { "" };
            format!(" Találatok ({count}{more}) ")
        }
    }
    fn searching(&self) -> &'static str {
        "Keresés..."
    }
    fn fulltext_all_fields(&self) -> &'static str {
        "Minden mező"
    }
    fn fulltext_mode_or(&self) -> &'static str {
        "bármely szó (OR)"
    }
    fn fulltext_mode_and(&self) -> &'static str {
        "minden szó (AND)"
    }
    fn fulltext_scope_document(&self) -> &'static str {
        "a dokumentumban"
    }
    fn fulltext_scope_chunk(&self) -> &'static str {
        "egy darabban"
    }
    fn key_match_mode(&self) -> &'static str {
        "Mód"
    }
    fn key_match_scope(&self) -> &'static str {
        "Hatókör"
    }
    fn key_highlight(&self) -> &'static str {
        "Kiemelés"
    }
    fn key_min_score(&self) -> &'static str {
        "Min. pont"
    }
    fn label_min_score(&self) -> &'static str {
        "Min. pontszám"
    }
    fn label_tokens(&self) -> &'static str {
        "Tokenek"
    }
    fn label_stop_words_removed(&self) -> &'static str {
        "Elhagyott töltelékszavak"
    }
    fn no_min_score(&self) -> &'static str {
        "nincs"
    }
    fn invalid_min_score(&self, text: &str) -> String {
        format!("A minimális pontszám nem szám: {text}")
    }
    fn analysis_title(&self, field: &str) -> String {
        format!(" Elemzés ({field} indexe szerint) ")
    }
    fn analysis_settings(
        &self,
        language: &str,
        accent_folding: bool,
        min_word_length: usize,
    ) -> String {
        let folding = if accent_folding { "igen" } else { "nem" };
        format!("Nyelv: {language} · ékezetek nélkül: {folding} · min. szóhossz: {min_word_length}")
    }
    fn label_language(&self) -> &'static str {
        "Nyelv"
    }
    fn label_min_word_length(&self) -> &'static str {
        "Min. szóhossz"
    }
    fn label_accent_folding(&self) -> &'static str {
        "Ékezetek nélkül"
    }
    fn label_algorithm(&self) -> &'static str {
        "Algoritmus"
    }
    fn label_threshold(&self) -> &'static str {
        "Küszöb (0–1)"
    }
    fn invalid_threshold(&self, text: &str) -> String {
        format!("A küszöb 0 és 1 közötti szám legyen: {text}")
    }
    fn max_vectors_hint(&self) -> &'static str {
        "100000 = a memória alapján"
    }
    fn fuzzy_title(&self) -> &'static str {
        "Hasonlósági (fuzzy) keresés"
    }
    fn key_context_block(&self) -> &'static str {
        "kontextusblokk"
    }
    fn key_diagnostics(&self) -> &'static str {
        "diagnosztika"
    }
    fn key_whole_document(&self) -> &'static str {
        "teljes dokumentum"
    }
    fn no_string_doc_id(&self) -> &'static str {
        "A kijelölt dokumentum doc_id-je nem szöveg, a darabjai nem tölthetők be"
    }
    fn document_chunks_title(&self, doc_id: &str, count: usize, merged: usize) -> String {
        format!(" {doc_id}: {count} darab ({merged} összevonva) ")
    }
    fn context_block_title(&self, documents: usize) -> String {
        format!(" Kontextusblokk ({documents} dokumentum) ")
    }
    fn search_diagnostics(
        &self,
        stage: &str,
        fusion: &str,
        calibration: &str,
        hyde: &str,
        total_chunks: usize,
    ) -> String {
        format!(
            "Diagnosztika: szakasz {stage}, fúzió {fusion}, kalibráció {calibration}, \
             HyDE {hyde}, {total_chunks} darab"
        )
    }
    fn search_degraded(&self, reason: &str) -> String {
        format!("Csökkentett keresés (csak BM25): {reason}")
    }
    fn no_fuzzy_index(&self) -> &'static str {
        "Nincs fuzzy index ezen a kollekción (index ablak: a → x, Ctrl+T)"
    }
    fn fuzzy_index_default(&self, algorithm: &str, threshold: f64) -> String {
        format!("az indexé ({algorithm}, {threshold})")
    }
    fn qualified_documents(&self, count: usize) -> String {
        format!("{count} dokumentum felelt meg")
    }
    fn confirm_title(&self) -> &'static str {
        "Megerősítés"
    }
    fn confirm_message(&self) -> &'static str {
        "Biztosan folytatod?"
    }
    fn yes(&self) -> &'static str {
        "Igen"
    }
    fn confirm_delete_document_title(&self) -> &'static str {
        "Dokumentum törlése"
    }
    fn confirm_delete_document(&self, collection: &str, preview: &str) -> String {
        format!("Biztosan törlöd a dokumentumot a(z) „{collection}” kollekcióból?\n\n{preview}")
    }
    fn confirm_drop_collection_title(&self) -> &'static str {
        "Kollekció törlése"
    }
    fn confirm_drop_collection(&self, name: &str, documents: usize) -> String {
        format!("Biztosan törlöd a(z) „{name}” kollekciót?\n\n{documents} dokumentum törlődik!")
    }
    fn confirm_drop_index_title(&self) -> &'static str {
        "Index törlése"
    }
    fn confirm_drop_index(&self, index: &str, collection: &str) -> String {
        format!("Biztosan törlöd a(z) „{index}” indexet?\n\nKollekció: {collection}")
    }
    fn confirm_drop_vector_index_title(&self) -> &'static str {
        "Vektorindex törlése"
    }
    fn confirm_drop_vector_index(&self, index: &str, collection: &str) -> String {
        format!("Biztosan törlöd a(z) „{index}” vektorindexet?\n\nKollekció: {collection}")
    }
    fn confirm_rollback_title(&self) -> &'static str {
        "Script visszaállítása"
    }
    fn confirm_rollback(&self, name: &str, version: u32) -> String {
        format!("Biztosan visszaállítod a(z) „{name}” scriptet a v{version} verzióra?")
    }
    fn rollback_button(&self) -> &'static str {
        "Visszaállítás"
    }
    fn confirm_disable_auto_embed_title(&self) -> &'static str {
        "Automatikus beágyazás kikapcsolása"
    }
    fn confirm_disable_auto_embed(&self, collection: &str) -> String {
        format!("Biztosan kikapcsolod az automatikus beágyazást a(z) „{collection}” kollekción?")
    }
    fn disable_button(&self) -> &'static str {
        "Kikapcsolás"
    }
    fn confirm_clear_cache_title(&self) -> &'static str {
        "Beágyazási gyorsítótár ürítése"
    }
    fn confirm_clear_cache(&self) -> &'static str {
        "Biztosan üríted a teljes beágyazási gyorsítótárat?"
    }
    fn clear_button(&self) -> &'static str {
        "Ürítés"
    }
    fn confirm_switch_database_title(&self) -> &'static str {
        "Adatbázisváltás a szerveren"
    }
    fn confirm_switch_database(&self, path: &str, host: &str) -> String {
        format!(
            "A(z) {host} szerver ezután a(z) „{path}” adatbázist szolgálja ki: a váltás minden csatlakozott kliensre hat, nem csak erre a TUI-ra."
        )
    }
    fn switch_button(&self) -> &'static str {
        "Váltás"
    }
    fn connect_title(&self) -> &'static str {
        "Kapcsolat a szerverhez"
    }
    fn key_connect(&self) -> &'static str {
        "Csatlakozás"
    }
    fn label_insecure(&self) -> &'static str {
        "TLS-tanúsítvány ellenőrzése nélkül"
    }
    fn connect_hint(&self) -> &'static str {
        "Csak erre a munkamenetre szól, a konfigurációs fájl nem változik. Sikertelen csatlakozásnál a régi kapcsolat marad."
    }
    fn connected_to(&self, host: &str) -> String {
        format!("Csatlakozva: {host}")
    }
    fn url_required(&self) -> &'static str {
        "Add meg a szerver URL-jét"
    }
    fn stdio_needs_db_path(&self) -> &'static str {
        "Stdio módban adatbázis-útvonal szükséges (pl. ./data.mlite)"
    }
    fn confirm_cancel_job_title(&self) -> &'static str {
        "Beágyazási job megszakítása"
    }
    fn confirm_cancel_job(&self, job_id: &str) -> String {
        format!("Biztosan megszakítod a(z) „{job_id}” beágyazási jobot?")
    }
    fn cancel_job_button(&self) -> &'static str {
        "Megszakítás"
    }

    fn filter_title(&self) -> &'static str {
        "Szűrő"
    }
    fn key_choose_field(&self) -> &'static str {
        "Mezőválasztás"
    }
    fn key_next(&self) -> &'static str {
        "Tovább"
    }
    fn field_title(&self, count: usize) -> String {
        if count == 0 {
            " Mező ".to_string()
        } else {
            format!(" Mező ({count} mező) [↑↓] ")
        }
    }
    fn field_placeholder_examples(&self) -> &'static str {
        "pl. name, age, email..."
    }
    fn field_placeholder_pick(&self) -> &'static str {
        "gépelj, vagy válassz a nyilakkal..."
    }
    fn label_operator(&self) -> &'static str {
        "Operátor"
    }
    fn label_value(&self) -> &'static str {
        "Érték"
    }
    fn value_placeholder(&self) -> &'static str {
        "keresett érték..."
    }
    fn hint_type_field(&self) -> &'static str {
        "Írj be egy mezőnevet (pl. name, age, email)"
    }
    fn hint_field_next(&self) -> &'static str {
        "Enter/Tab: tovább az operátorra"
    }
    fn hint_operator(&self) -> &'static str {
        "←/→: operátorválasztás, Enter/Tab: tovább"
    }
    fn hint_add_exists(&self) -> &'static str {
        "Enter: feltétel hozzáadása (érték nem kell)"
    }
    fn hint_type_value(&self) -> &'static str {
        "Írd be az értéket | ^T: értéktípus | ^S: azonnali keresés"
    }
    fn hint_add_condition(&self) -> &'static str {
        "Enter: feltétel hozzáadása | ^T: értéktípus | ^S: azonnali keresés"
    }
    fn hint_filters(&self) -> &'static str {
        "Enter: szerkesztés | Del: törlés | o: VAGY | n: tagadás | Ctrl+↑↓: mozgatás | ^S"
    }
    fn hint_sort(&self) -> &'static str {
        "←/→: mezőválasztás | Space: irány | ^S: keresés"
    }
    fn active_filters_title(&self, count: usize) -> String {
        format!(" Aktív szűrők ({count}) ")
    }
    fn no_active_filters(&self) -> &'static str {
        "Nincs aktív szűrő – adj hozzá egyet!"
    }
    fn label_sort(&self) -> &'static str {
        "Rendezés"
    }
    fn no_sort(&self) -> &'static str {
        "Nincs rendezés"
    }
    fn press_ctrl_s_to_search(&self) -> &'static str {
        "Nyomd meg a ^S-t a kereséshez"
    }
    fn add_filters(&self) -> &'static str {
        "Adj hozzá szűrőket"
    }
    fn query_title(&self) -> &'static str {
        "Lekérdezés-építő"
    }
    fn aggregate_title(&self) -> &'static str {
        "Aggregáció (pipeline)"
    }
    fn pipeline_must_be_array(&self) -> &'static str {
        "A pipeline JSON tömb legyen: [{\"$match\": ...}, ...]"
    }
    fn label_projection(&self) -> &'static str {
        "Projekció"
    }
    fn label_hint(&self) -> &'static str {
        "Index (hint)"
    }
    fn option_must_be_object(&self, label: &str) -> String {
        format!("{label}: JSON objektum legyen, pl. {{\"mező\": 1}}")
    }
    fn key_options(&self) -> &'static str {
        "Opciók"
    }
    fn key_run(&self) -> &'static str {
        "Futtatás"
    }
    fn key_plan(&self) -> &'static str {
        "Terv"
    }
    fn key_templates(&self) -> &'static str {
        "Sablonok"
    }
    fn query_results_header(&self, count: usize, total: usize) -> String {
        if total > count {
            format!("Találatok ({count}/{total}) [^j/k] [Enter: szűrő]:")
        } else {
            format!("Találatok ({count}) [^j/k] [Enter: szűrő]:")
        }
    }
    fn label_result(&self) -> &'static str {
        "Eredmény"
    }
    fn query_prompt(&self) -> &'static str {
        "Írj egy lekérdezést, és nyomd meg a ^S-t (Ctrl+S)"
    }
    fn query_status(&self, line: usize, column: usize, collection: &str, plan: bool) -> String {
        {
            let plan = if plan { " [terv]" } else { "" };
            format!("Sor: {line} Oszlop: {column} | Kollekció: {collection}{plan}")
        }
    }
    fn query_plan_title(&self) -> &'static str {
        "Lekérdezési terv"
    }
    fn label_plan(&self) -> &'static str {
        "Terv"
    }
    fn label_index(&self) -> &'static str {
        "Index"
    }
    fn label_estimated_rows(&self) -> &'static str {
        "Becsült sorok"
    }
    fn label_stage(&self) -> &'static str {
        "Szakasz"
    }
    fn label_cost(&self) -> &'static str {
        "Költség"
    }
    fn label_reason(&self) -> &'static str {
        "Indoklás"
    }
    fn no_query_plan(&self) -> &'static str {
        "Nincs lekérdezési terv. Nyomd meg a ^E-t."
    }
    fn query_plan_toggle_hint(&self) -> &'static str {
        "[^E] Váltás az eredmények és a terv között"
    }
    fn server_info_title(&self) -> &'static str {
        "Szerverinfó [j/k: görgetés, Esc: bezárás]"
    }
    fn loading(&self) -> &'static str {
        "Betöltés..."
    }
    fn database_info(&self) -> &'static str {
        "Adatbázis-információk"
    }
    fn label_server(&self) -> &'static str {
        "Szerver"
    }
    fn label_api_key(&self) -> &'static str {
        "API-kulcs"
    }
    fn api_key_required(&self) -> &'static str {
        "Kötelező"
    }
    fn api_key_not_required(&self) -> &'static str {
        "Nem szükséges"
    }
    fn label_database(&self) -> &'static str {
        "Adatbázis"
    }
    fn label_file_size(&self) -> &'static str {
        "Fájlméret"
    }
    fn label_collection_count(&self) -> &'static str {
        "Kollekciók száma"
    }
    fn label_total_documents(&self) -> &'static str {
        "Összes dokumentum"
    }
    fn label_total_indexes(&self) -> &'static str {
        "Összes index"
    }
    fn label_of_which_vector(&self) -> &'static str {
        "ebből vektor"
    }
    fn vector_index_summary(&self, indexes: usize, vectors: usize) -> String {
        format!("{indexes} ({vectors} vektor)")
    }
    fn label_collections(&self) -> &'static str {
        "Kollekciók"
    }
    fn available_tools(&self, count: usize) -> String {
        format!("Elérhető MCP-eszközök ({count})")
    }
    fn available_prompts(&self, count: usize) -> String {
        format!("Elérhető MCP-promptok ({count})")
    }
    fn no_description(&self) -> &'static str {
        "Nincs leírás"
    }
    fn protocol_version(&self, version: &str) -> String {
        format!("MCP-protokollverzió: {version}")
    }

    fn filter_operator(&self, operator: FilterOperator) -> &'static str {
        match operator {
            FilterOperator::Equals => "=",
            FilterOperator::NotEquals => "≠",
            FilterOperator::GreaterThan => ">",
            FilterOperator::LessThan => "<",
            FilterOperator::GreaterOrEq => ">=",
            FilterOperator::LessOrEq => "<=",
            FilterOperator::Contains => "tartalmazza",
            FilterOperator::StartsWith => "ezzel kezdődik",
            FilterOperator::EndsWith => "ezzel végződik",
            FilterOperator::Exists => "létezik",
            FilterOperator::In => "listában",
            FilterOperator::NotIn => "nincs a listában",
            FilterOperator::Type => "típusa",
            FilterOperator::Size => "elemszáma",
            FilterOperator::All => "mindet tartalmazza",
            FilterOperator::ElemMatch => "eleme illeszkedik",
            FilterOperator::Regex => "regex",
            FilterOperator::Fuzzy => "hasonló",
            FilterOperator::Text => "szöveg",
        }
    }
    fn value_type(&self, value_type: ValueType) -> &'static str {
        match value_type {
            ValueType::Auto => "automatikus",
            ValueType::Text => "szöveg",
            ValueType::Json => "JSON",
        }
    }
    fn filter_list_must_be_array(&self) -> &'static str {
        "A listának JSON-tömbnek kell lennie, pl. [\"a,b\", 5]"
    }
    fn filter_size_must_be_count(&self) -> &'static str {
        "Az elemszám egy nemnegatív egész szám"
    }
    fn filter_elem_match_must_be_object(&self) -> &'static str {
        "Az elemfeltétel egy JSON-objektum, pl. {\"ár\": {\"$gt\": 5}}"
    }
    fn filter_not(&self) -> &'static str {
        "NEM"
    }
    fn filter_or(&self) -> &'static str {
        "VAGY"
    }
    fn sort_direction(&self, direction: SortDirection) -> &'static str {
        match direction {
            SortDirection::Asc => "↑ növekvő",
            SortDirection::Desc => "↓ csökkenő",
        }
    }
    fn query_template(&self, template: QueryTemplate) -> &'static str {
        match template {
            QueryTemplate::All => "Mind",
            QueryTemplate::ById => "_id alapján",
            QueryTemplate::Equals => "Egyenlőség",
            QueryTemplate::GreaterThan => "Nagyobb mint",
            QueryTemplate::LessThan => "Kisebb mint",
            QueryTemplate::In => "Listában",
            QueryTemplate::Exists => "Létezik",
            QueryTemplate::Regex => "Regex",
            QueryTemplate::And => "ÉS",
            QueryTemplate::Or => "VAGY",
            QueryTemplate::MatchGroup => "$match + $group",
            QueryTemplate::GroupCount => "Csoportosítás és darabszám",
            QueryTemplate::SortLimit => "Rendezés és korlát",
            QueryTemplate::Project => "Mezők kiválasztása ($project)",
        }
    }
    fn tool_category(&self, category: ToolCategory) -> &'static str {
        match category {
            ToolCategory::Database => "Adatbázis",
            ToolCategory::Collections => "Kollekciók",
            ToolCategory::Query => "Lekérdezés",
            ToolCategory::Insert => "Beszúrás",
            ToolCategory::Update => "Módosítás",
            ToolCategory::Delete => "Törlés",
            ToolCategory::Count => "Számlálás",
            ToolCategory::Aggregate => "Aggregáció",
            ToolCategory::Indexes => "Indexek",
            ToolCategory::Schema => "Séma",
            ToolCategory::Scripts => "Scriptek",
            ToolCategory::Fuzzy => "Fuzzy keresés",
            ToolCategory::Other => "Egyéb",
        }
    }

    fn no(&self) -> &'static str {
        "Nem"
    }
    fn key_new(&self) -> &'static str {
        "Új"
    }
    fn key_tabs(&self) -> &'static str {
        "Fülek"
    }
    fn key_next_field(&self) -> &'static str {
        "Következő mező"
    }
    fn label_status(&self) -> &'static str {
        "Állapot"
    }
    fn label_field_name(&self) -> &'static str {
        "Mezőnév"
    }
    fn status_active(&self) -> &'static str {
        "Aktív"
    }
    fn api_keys_title(&self) -> &'static str {
        "API-kulcsok"
    }
    fn key_revoke(&self) -> &'static str {
        "Visszavonás"
    }
    fn admin_needs_localhost(&self) -> &'static str {
        "(Az adminműveletekhez localhost-kapcsolat kell)"
    }
    fn admin_needs_key(&self) -> &'static str {
        "(Az adminműveletekhez állítsd be az IRONBASE_ADMIN_KEY-t)"
    }
    fn new_key_label(&self) -> &'static str {
        "Új kulcs"
    }
    fn new_key_warning(&self) -> &'static str {
        "(másold most, többé nem jelenik meg!)"
    }
    fn no_api_keys(&self) -> &'static str {
        "Nincs API-kulcs"
    }
    fn label_key(&self) -> &'static str {
        "Kulcs"
    }
    fn status_revoked(&self) -> &'static str {
        "Visszavonva"
    }
    fn enter_new_key_name(&self) -> &'static str {
        "Add meg az új API-kulcs nevét:"
    }
    fn confirm_revoke_key(&self, name: &str) -> String {
        format!("Biztosan visszavonod a(z) „{name}” API-kulcsot?")
    }
    fn confirm_delete_key(&self, name: &str) -> String {
        format!("Biztosan TÖRLÖD a(z) „{name}” API-kulcsot?")
    }
    fn listeners_title(&self) -> &'static str {
        "Listenerek"
    }
    fn key_enable(&self) -> &'static str {
        "Engedélyezés"
    }
    fn key_disable(&self) -> &'static str {
        "Letiltás"
    }
    fn restart_needed(&self) -> &'static str {
        "A változások a szerver újraindítása után lépnek életbe"
    }
    fn no_listeners(&self) -> &'static str {
        "Nincs beállított listener"
    }
    fn label_bind(&self) -> &'static str {
        "Cím"
    }
    fn status_disabled(&self) -> &'static str {
        "Letiltva"
    }
    fn enter_listener_details(&self) -> &'static str {
        "Add meg a listener adatait (Tab: mezőváltás):"
    }
    fn label_bind_address(&self) -> &'static str {
        "Kötési cím"
    }
    fn checkbox_enabled(&self) -> &'static str {
        "[x] Engedélyezve"
    }
    fn checkbox_disabled(&self) -> &'static str {
        "[ ] Letiltva"
    }
    fn space_to_toggle(&self) -> &'static str {
        "(Space: váltás)"
    }
    fn confirm_delete_listener(&self, id: &str) -> String {
        format!("Biztosan TÖRLÖD a(z) „{id}” listenert?")
    }
    fn confirm_enable_listener(&self, id: &str) -> String {
        format!("Biztosan engedélyezed a(z) „{id}” listenert?")
    }
    fn confirm_disable_listener(&self, id: &str) -> String {
        format!("Biztosan letiltod a(z) „{id}” listenert?")
    }
    fn listener_read_only(&self) -> &'static str {
        "Csak olvasható: a listenerek kezeléséhez localhost-kapcsolat kell"
    }
    fn vector_search_title(&self) -> &'static str {
        "Vektorkeresés"
    }
    fn tab_create_index(&self) -> &'static str {
        "Index létrehozása"
    }
    fn tab_list_indexes(&self) -> &'static str {
        "Indexlista"
    }
    fn label_k_limit(&self) -> &'static str {
        "K (korlát)"
    }
    fn label_vector_json(&self) -> &'static str {
        "Vektor (JSON-tömb)"
    }
    fn label_filter_optional(&self) -> &'static str {
        "Szűrő (nem kötelező, JSON)"
    }
    fn vector_results_title(&self, count: usize, loading: bool) -> String {
        if loading {
            " Találatok (betöltés...) ".to_string()
        } else {
            format!(" Találatok ({count}) ")
        }
    }
    fn no_vector_results(&self) -> &'static str {
        "Nincs találat. Add meg a vektort, és nyomd meg az Entert."
    }
    fn key_toggle_metric(&self) -> &'static str {
        "Metrikaváltás"
    }
    fn label_dimension(&self) -> &'static str {
        "Dimenzió"
    }
    fn label_distance_metric(&self) -> &'static str {
        "Távolságmetrika [Space: váltás]"
    }
    fn metric_cosine(&self) -> &'static str {
        "Koszinusz (embeddingekhez ajánlott)"
    }
    fn metric_euclidean(&self) -> &'static str {
        "Euklideszi (L2-távolság)"
    }
    fn metric_dot_product(&self) -> &'static str {
        "Skaláris szorzat (normalizált vektorokhoz)"
    }
    fn dimension_tip(&self) -> &'static str {
        "Tipp: a szokásos embeddingek dimenziója 384, 768 vagy 1536."
    }
    fn vector_indexes_title(&self, count: usize) -> String {
        format!(" Vektorindexek ({count}) ")
    }
    fn no_vector_indexes(&self) -> &'static str {
        "Nincs vektorindex. Az „Index létrehozása” fülön hozhatsz létre egyet."
    }
    fn vector_index_row(
        &self,
        name: &str,
        field: &str,
        dimension: usize,
        metric: &str,
        vectors: usize,
    ) -> String {
        format!("{name} | {field} | dim:{dimension} | {metric} | {vectors} vektor")
    }
    fn index_title(&self) -> &'static str {
        "Indexkezelés"
    }
    fn key_analyze(&self) -> &'static str {
        "Elemzés"
    }
    fn existing_indexes_title(&self, analyzing: bool) -> String {
        if analyzing {
            " Meglévő indexek (elemzés...) ".to_string()
        } else {
            " Meglévő indexek ".to_string()
        }
    }
    fn no_indexes_only_id(&self) -> &'static str {
        "Nincs index (csak _id)"
    }
    fn index_statistics_title(&self) -> &'static str {
        "Indexstatisztika"
    }
    fn no_index_selected(&self) -> &'static str {
        "Nincs kiválasztott index"
    }
    fn load_statistics_hint(&self) -> &'static str {
        "Statisztika betöltése: [a] Elemzés"
    }
    fn staleness_partial(&self) -> &'static str {
        "Részleges"
    }
    fn staleness_stale(&self) -> &'static str {
        "Elavult"
    }
    fn label_keys(&self) -> &'static str {
        "Kulcsok"
    }
    fn label_distinct(&self) -> &'static str {
        "Különböző"
    }
    fn label_histogram(&self) -> &'static str {
        "Hisztogram"
    }
    fn create_index_title(&self) -> &'static str {
        "Új index létrehozása"
    }
    fn label_fields_comma(&self) -> &'static str {
        "Mezők (vesszővel)"
    }
    fn label_compound(&self) -> &'static str {
        "Összetett"
    }
    fn compound_field_count(&self, count: usize) -> String {
        format!(" [{count} mező]")
    }
    fn label_unique(&self) -> &'static str {
        "Egyedi"
    }
    fn label_sparse(&self) -> &'static str {
        "Ritka"
    }
    fn sparse_hint(&self) -> &'static str {
        "(csak a mezőt tartalmazó dokumentumok)"
    }
    fn stale_indexes(&self, count: usize) -> String {
        format!("{count} elavult index – [a] Elemzés")
    }

    fn confirm_discard_title(&self) -> &'static str {
        "Elvetés megerősítése"
    }
    fn confirm_discard(&self) -> &'static str {
        "Biztosan elveted a nem mentett változtatásokat?"
    }
    fn confirm_delete_script_title(&self) -> &'static str {
        "Törlés megerősítése"
    }
    fn confirm_delete_script(&self) -> &'static str {
        "Biztosan törlöd ezt a scriptet?"
    }
    fn scripts_title(&self) -> &'static str {
        "IronRhai scriptek"
    }
    fn key_edit(&self) -> &'static str {
        "Szerkesztés"
    }
    fn key_history(&self) -> &'static str {
        "Előzmények"
    }
    fn key_inline(&self) -> &'static str {
        "Azonnali"
    }
    fn key_back(&self) -> &'static str {
        "Vissza"
    }
    fn key_save_run(&self) -> &'static str {
        "Mentés/futtatás"
    }
    fn key_focus(&self) -> &'static str {
        "Fókusz"
    }
    fn key_view(&self) -> &'static str {
        "Megtekintés"
    }
    fn no_scripts(&self) -> &'static str {
        "Nincsenek scriptek. Új script: [n]."
    }
    fn run_count(&self, count: u64) -> String {
        format!("{count:>5} futás")
    }
    fn no_description_parens(&self) -> &'static str {
        "(nincs leírás)"
    }
    fn never(&self) -> &'static str {
        "soha"
    }
    fn label_description(&self) -> &'static str {
        "Leírás"
    }
    fn label_last_run(&self) -> &'static str {
        "Utolsó futás"
    }
    fn script_editor_new_title(&self) -> &'static str {
        "IronRhai – új script"
    }
    fn script_editor_inline_title(&self) -> &'static str {
        "IronRhai – azonnali"
    }
    fn script_editor_title(&self) -> &'static str {
        "IronRhai-szerkesztő"
    }
    fn label_tags(&self) -> &'static str {
        "Tagek"
    }
    fn label_code(&self) -> &'static str {
        "Kód"
    }
    fn label_params_json(&self) -> &'static str {
        "Paraméterek (JSON)"
    }
    fn script_logs(&self, count: usize, first: &str) -> String {
        format!(" | Naplók: [{count}] {first}")
    }
    fn result_error(&self) -> &'static str {
        "HIBA"
    }
    fn script_result_placeholder(&self) -> &'static str {
        "Eredmény: (^S: futtatás)"
    }
    fn script_history_title(&self, name: &str) -> String {
        format!("IronRhai-előzmények: {name}")
    }
    fn no_version_history(&self) -> &'static str {
        "Nincsenek korábbi verziók."
    }
    fn history_version_input(&self, current: u32, typed: usize) -> String {
        let typed = if typed > 0 {
            format!("v{typed}")
        } else {
            "_".to_string()
        };
        format!("Jelenlegi: v{current}   Verzió száma: {typed}")
    }
    fn key_version_number(&self) -> &'static str {
        "Verziószám"
    }
    fn script_stats(
        &self,
        runs: u64,
        last_success: Option<bool>,
        avg_ms: f64,
        total_ms: u64,
    ) -> String {
        let last = match last_success {
            Some(true) => "sikeres",
            Some(false) => "sikertelen",
            None => "—",
        };
        format!("{runs} futás · utolsó: {last} · átlag {avg_ms:.1} ms · össz. {total_ms} ms")
    }
    fn admin_collections_title(&self) -> &'static str {
        "Kollekciók adminisztrálása"
    }
    fn key_new_system_collection(&self) -> &'static str {
        "új rendszerkollekció"
    }
    fn flag_system(&self) -> &'static str {
        "rendszer"
    }
    fn flag_protected(&self) -> &'static str {
        "védett"
    }
    fn flag_hidden(&self) -> &'static str {
        "rejtett"
    }
    fn flags_unknown(&self) -> &'static str {
        "(a jelzők ismeretlenek: 1.0.716 előtti szerver)"
    }
    fn enter_system_collection_name(&self) -> &'static str {
        "Az új rendszerkollekció neve (szokás szerint _system. előtaggal)"
    }
    fn confirm_force_drop(&self, name: &str) -> String {
        format!("Végleges törlés, védelem ellenére is – írd be: {name}")
    }
    fn drop_name_mismatch(&self) -> &'static str {
        "A beírt név nem a kijelölt kollekció neve"
    }
    fn system_collection_created(&self, name: &str) -> String {
        format!("Rendszerkollekció létrehozva: {name}")
    }
    fn collection_flag_set(&self, name: &str, flag: CollectionFlag, on: bool) -> String {
        let flag = match flag {
            CollectionFlag::System => self.flag_system(),
            CollectionFlag::Protected => self.flag_protected(),
            CollectionFlag::Hidden => self.flag_hidden(),
        };
        let state = if on { "bekapcsolva" } else { "kikapcsolva" };
        format!("„{name}”: {flag} – {state}")
    }
    fn key_acl_cleanup(&self) -> &'static str {
        "árva szabályok törlése"
    }
    fn confirm_acl_cleanup_title(&self) -> &'static str {
        "Árva ACL-szabályok törlése"
    }
    fn confirm_acl_cleanup(&self) -> &'static str {
        "Törlöd a már nem létező kollekciók ACL-szabályait? Ha ilyen nevű kollekció \
         később újra létrejön, az alapértelmezett szabályok vonatkoznak rá."
    }
    fn acl_cleanup_done(&self, found: usize, deleted: usize, collections: &[String]) -> String {
        if found == 0 {
            return "Nincs árva ACL-szabály".to_string();
        }
        let names = collections.join(", ");
        if deleted == found {
            format!("{deleted} árva ACL-szabály törölve: {names}")
        } else {
            format!("{found} árva ACL-szabályból {deleted} törölve: {names}")
        }
    }
    fn mcp_browser_title(&self) -> &'static str {
        "MCP-erőforrások és promptok"
    }
    fn tab_resources(&self) -> &'static str {
        "Erőforrások"
    }
    fn tab_prompts(&self) -> &'static str {
        "Promptok"
    }
    fn no_resources(&self) -> &'static str {
        "A szerver nem ad erőforrást"
    }
    fn no_prompts(&self) -> &'static str {
        "A szerver nem ad promptot"
    }
    fn prompt_arguments_title(&self, name: &str) -> String {
        format!("„{name}” argumentumai (* kötelező)")
    }
    fn argument_required(&self, name: &str) -> String {
        format!("Kötelező argumentum: {name}")
    }
    fn label_ping(&self) -> &'static str {
        "Válaszidő (ping)"
    }
    fn ping_ms(&self, ms: f64) -> String {
        format!("{ms:.1} ms")
    }
    fn code_preview_title(&self) -> &'static str {
        "Kód előnézete"
    }

    fn rag_title(&self) -> &'static str {
        "RAG és embedding"
    }
    fn tab_import(&self) -> &'static str {
        "Importálás"
    }
    fn tab_models(&self) -> &'static str {
        "Modellek"
    }
    fn tab_jobs(&self) -> &'static str {
        "Jobok"
    }
    fn label_query(&self) -> &'static str {
        "Lekérdezés"
    }
    fn label_limit(&self) -> &'static str {
        "Korlát"
    }
    fn rag_results_title(&self, count: usize, loading: bool, trimmed: bool) -> String {
        if loading {
            " Találatok (betöltés...) ".to_string()
        } else if trimmed {
            format!(" Találatok ({count}, rövidítve) ")
        } else {
            format!(" Találatok ({count}) ")
        }
    }
    fn no_rag_results(&self) -> &'static str {
        "Nincs találat. Írd be a lekérdezést, és nyomd meg az Entert."
    }
    fn key_fields(&self) -> &'static str {
        "Mezők"
    }
    fn key_import(&self) -> &'static str {
        "Importálás"
    }
    fn label_title_optional(&self) -> &'static str {
        "Cím (nem kötelező)"
    }
    fn title_placeholder(&self) -> &'static str {
        "A dokumentum címe..."
    }
    fn content_title(&self, chars: usize) -> String {
        format!(" Tartalom ({chars} karakter) ")
    }
    fn content_placeholder(&self) -> &'static str {
        "Illeszd be vagy írd ide a tartalmat..."
    }
    fn label_chunk_size(&self) -> &'static str {
        "Darabméret"
    }
    fn label_overlap(&self) -> &'static str {
        "Átfedés"
    }
    fn key_stats(&self) -> &'static str {
        "Statisztika"
    }
    fn rag_collections_title(&self, count: usize) -> String {
        format!(" RAG-kollekciók ({count}) ")
    }
    fn no_rag_collections(&self) -> &'static str {
        "Nincs RAG-kollekció. Új: [c]."
    }
    fn key_toggle(&self) -> &'static str {
        "Váltás"
    }
    fn label_collection_name(&self) -> &'static str {
        "Kollekciónév"
    }
    fn label_embedding_field(&self) -> &'static str {
        "Embedding-mező"
    }
    fn label_text_field(&self) -> &'static str {
        "Szövegmező"
    }
    fn label_provider_space(&self) -> &'static str {
        "Szolgáltató [Space]"
    }
    fn label_language_space(&self) -> &'static str {
        "Nyelv [Space]"
    }
    fn key_enable_auto_embed(&self) -> &'static str {
        "Automatikus beágyazás"
    }
    fn auto_embed_form_provider(&self, provider: &str, model: Option<&str>) -> String {
        match model {
            Some(model) => format!("Szolgáltató: {provider} ({model})"),
            None => format!("Szolgáltató: {provider}"),
        }
    }
    fn server_default_provider(&self) -> &'static str {
        "a szerver alapértelmezettje"
    }
    fn label_skip_if_exists(&self) -> &'static str {
        "Meglévő vektort megtart"
    }
    fn label_chunking(&self) -> &'static str {
        "Darabolás"
    }
    fn chunking_whole_text(&self) -> &'static str {
        "nincs (egy szövegként)"
    }
    fn dimension_from_provider(&self) -> &'static str {
        "0 = a szolgáltatóé"
    }
    fn auto_embed_space(
        &self,
        model: Option<&str>,
        dimension: Option<usize>,
        chunking: Option<(&str, usize, usize)>,
        skip_if_exists: bool,
    ) -> String {
        let model = model.unwrap_or("ismeretlen modell");
        let dimension = dimension.map_or_else(|| "?".to_string(), |d| d.to_string());
        let mut text = format!("{model}, {dimension} dim");
        match chunking {
            Some((mode, size, overlap)) => {
                text.push_str(&format!(", darabolás: {mode} {size}/{overlap}"))
            }
            None => text.push_str(", darabolás nélkül"),
        }
        if skip_if_exists {
            text.push_str(", meglévő vektort megtart");
        }
        text
    }
    fn auto_embed_reembed_field(&self, field: &str) -> String {
        format!("Újrabeágyazás ide: {field}")
    }
    fn key_cache_stats(&self) -> &'static str {
        "Gyorsítótár-statisztika"
    }
    fn key_clear_cache(&self) -> &'static str {
        "Gyorsítótár ürítése"
    }
    fn key_test_embed(&self) -> &'static str {
        "Próbabeágyazás"
    }
    fn embedding_models_title(&self, count: usize) -> String {
        format!(" Embedding-modellek ({count}) ")
    }
    fn loading_models(&self) -> &'static str {
        "Modellek betöltése..."
    }
    fn auto_embed_title(&self) -> &'static str {
        "Automatikus beágyazás"
    }
    fn cache_title(&self) -> &'static str {
        "Gyorsítótár"
    }
    fn key_embed(&self) -> &'static str {
        "Beágyazás"
    }
    fn text_to_embed_title(&self) -> &'static str {
        "Beágyazandó szöveg"
    }
    fn type_text_here(&self) -> &'static str {
        "Írd ide a szöveget..."
    }
    fn no_result_yet(&self) -> &'static str {
        "Még nincs eredmény"
    }
    fn key_cancel_job(&self) -> &'static str {
        "Job megszakítása"
    }
    fn jobs_title(&self, count: usize) -> String {
        format!(" Jobok ({count}) ")
    }
    fn no_jobs(&self) -> &'static str {
        "Nincs job. Frissítés: [r]."
    }
    fn import_result(
        &self,
        doc_id: &str,
        created: usize,
        replaced: u64,
        language_ignored: bool,
    ) -> String {
        {
            let mut text = format!("Importálva: „{doc_id}”, {created} darab létrehozva");
            if replaced > 0 {
                text.push_str(&format!(", {replaced} lecserélve"));
            }
            if language_ignored {
                text.push_str(
                    " (a nyelv figyelmen kívül maradt: a kollekció a sajátját tartja meg)",
                );
            }
            text
        }
    }
    fn rag_collection_row(
        &self,
        name: &str,
        chunks: &dyn Display,
        documents: &dyn Display,
        provider: Option<&str>,
    ) -> String {
        {
            let provider = provider.unwrap_or("nincs RAG-konfiguráció");
            format!("{name} | {chunks} darab | {documents} dokumentum | {provider}")
        }
    }
    fn model_row(&self, provider: &str, model: &str, dimension: usize, available: bool) -> String {
        {
            let status = if available { "OK" } else { "nem elérhető" };
            format!("{provider} | {model} | dim:{dimension} | {status}")
        }
    }
    fn not_loaded(&self) -> &'static str {
        "Nincs betöltve"
    }
    fn auto_embed_off(&self) -> &'static str {
        "Kikapcsolva"
    }
    fn auto_embed_status(
        &self,
        enabled: bool,
        source: &str,
        target: &str,
        provider: &str,
        reembed_pending: bool,
        provider_removed: bool,
    ) -> String {
        {
            let state = if enabled {
                "Bekapcsolva"
            } else {
                "Beállítva, kikapcsolva"
            };
            let mut text = format!("{state}: {source} -> {target} ({provider})");
            if reembed_pending {
                text.push_str(" | újrabeágyazás folyamatban");
            }
            if provider_removed {
                text.push_str(" | a szolgáltató megszűnt: kapcsold be újra");
            }
            text
        }
    }
    fn cache_not_loaded(&self) -> &'static str {
        "Betöltés: [c]"
    }
    fn cache_disabled_on_server(&self) -> &'static str {
        "A szerveren kikapcsolva"
    }
    fn cache_stats(
        &self,
        entries: usize,
        max_entries: usize,
        hit_rate: f64,
        hits: u64,
        misses: u64,
    ) -> String {
        format!("{entries}/{max_entries} bejegyzés | {hit_rate:.1}% találati arány ({hits} találat, {misses} hiány)")
    }
    fn embed_result(&self, provider: &str, model: &str, dimension: usize, preview: &str) -> String {
        format!("Szolgáltató: {provider} ({model}) | Dim: {dimension} | [{preview}]")
    }
    fn job_pending(&self) -> &'static str {
        "várakozik"
    }
    fn job_running(&self, progress: f64) -> String {
        format!("fut {progress:.0}%")
    }
    fn job_completed(&self) -> &'static str {
        "kész"
    }
    fn job_failed(&self, error: &str) -> String {
        format!("sikertelen: {error}")
    }
    fn job_cancelled(&self) -> &'static str {
        "megszakítva"
    }
    fn job_backfill(&self, collection: &str) -> String {
        format!("visszamenőleges beágyazás: {collection}")
    }
    fn job_import(&self, collection: &str, doc_id: &str) -> String {
        format!("importálás: {collection} / {doc_id}")
    }
    fn job_compact(&self) -> &'static str {
        "tömörítés"
    }
    fn maintenance_title(&self) -> &'static str {
        "Karbantartás"
    }
    fn storage_wastage(
        &self,
        file_mb: u64,
        live_mb: u64,
        bloat_ratio: &str,
        dead_writes: u64,
    ) -> String {
        format!("  Fájl: {file_mb} MB, élő adat kb. {live_mb} MB, arány: {bloat_ratio}, elavult írás: {dead_writes}")
    }
    fn key_refresh(&self) -> &'static str {
        "frissítés"
    }
    fn maintenance_needs_localhost(&self) -> &'static str {
        "A checkpoint és a compact csak localhost-kapcsolaton érhető el"
    }
    fn checkpoint_done(&self, indexes: usize, wal_before: &str, wal_ops: u64, ms: u64) -> String {
        format!("Checkpoint kész: {indexes} index kiírva, WAL {wal_before} → 0, {wal_ops} művelet, {ms} ms")
    }
    fn confirm_compact_title(&self) -> &'static str {
        "Adatbázis tömörítése"
    }
    fn confirm_compact(&self) -> &'static str {
        "A compact a háttérben újraírja az adatbázisfájlt, és minden vektorindexet újraépít. Nagy adatbázison ez sokáig tarthat (percekig, nagy HNSW-nél akár negyedóráig), és közben terheli a szervert. Az olvasás és az írás közben is működik."
    }
    fn compact_button(&self) -> &'static str {
        "Tömörítés"
    }
    fn compact_started(&self, job_id: &str) -> String {
        format!("Compact elindult a háttérben ({job_id}); állapot: [r]")
    }
    fn compact_job_gone(&self, job_id: &str) -> String {
        format!("A(z) {job_id} job már nem szerepel a szerveren (befejeződött)")
    }
    fn transaction_title(&self) -> &'static str {
        "Tranzakció"
    }
    fn no_open_transaction(&self) -> &'static str {
        "Nincs nyitott tranzakció"
    }
    fn transaction_hint_open(&self) -> &'static str {
        "Amíg nyitva van, a dokumentum beszúrása, szerkesztése és törlése ide kerül; a böngésző a commitig a korábbi állapotot mutatja. Az első írástól a szerver minden más írása (bármely kliensé) erre vár; a tömeges írás, az adatbázis- és a kapcsolatváltás a lezárásig nem fut."
    }
    fn transaction_hint_none(&self) -> &'static str {
        "Indítás után a dokumentum beszúrása, szerkesztése és törlése a tranzakcióba kerül, és a commitkor egyszerre tárolódik."
    }
    fn key_begin(&self) -> &'static str {
        "indítás"
    }
    fn write_lock_free(&self) -> &'static str {
        "A szerver írási zárja szabad."
    }
    fn write_lock_own(&self) -> &'static str {
        "A szerver írási zárját ez a tranzakció tartja."
    }
    fn transaction_writes_title(&self) -> &'static str {
        "Írások (legújabb elöl)"
    }
    fn label_insert(&self) -> &'static str {
        "Beszúrás"
    }
    fn confirm_rollback_transaction_title(&self) -> &'static str {
        "Tranzakció visszagörgetése"
    }
    fn rollback_transaction_button(&self) -> &'static str {
        "Rollback"
    }
    fn confirm_quit_transaction_title(&self) -> &'static str {
        "Kilépés nyitott tranzakcióval"
    }
    fn quit_button(&self) -> &'static str {
        "Kilépés"
    }
    fn finish_transaction_first(&self, id: &str) -> String {
        format!("Nyitott tranzakció (#{id}): előbb commit vagy rollback (a → t)")
    }
    fn transaction_already_open(&self, id: &str) -> String {
        format!("Már nyitva van egy tranzakció (#{id})")
    }
    fn transaction_begun(&self, id: &str) -> String {
        format!("Tranzakció elindítva (#{id})")
    }
    fn transaction_committed(&self, id: &str, writes: usize) -> String {
        format!("Tranzakció véglegesítve (#{id}, {writes} írás)")
    }
    fn transaction_rolled_back(&self, id: &str, writes: usize) -> String {
        format!("Tranzakció visszagörgetve (#{id}, {writes} írás elvetve)")
    }
    fn written_in_transaction(&self, id: &str, writes: usize) -> String {
        format!("A tranzakcióba írva (#{id}, {writes}. írás); a commit után látszik")
    }
    fn confirm_rollback_transaction(&self, id: &str, writes: usize) -> String {
        format!("A(z) #{id} tranzakció {writes} írása elvész. Visszagörgeted?")
    }
    fn confirm_quit_transaction(&self, id: &str, writes: usize) -> String {
        format!("A(z) #{id} tranzakció {writes} írása nincs véglegesítve: kilépéskor visszagörgetődik. Kilépsz?")
    }
    fn transaction_open(&self, id: &str, writes: usize, secs: u64) -> String {
        format!("Nyitott tranzakció #{id}: {writes} írás, {secs} s óta")
    }
    fn write_lock_other(&self, holder: &str) -> String {
        format!("A szerver írási zárját egy másik tranzakció (#{holder}) tartja: az írások rá várnak (5 s után hibával).")
    }
    fn header_transaction(&self, id: &str, writes: usize) -> String {
        format!("[TX #{id}: {writes}]")
    }
    fn script_name_line(&self, name: &str) -> String {
        format!("Script: „{name}”")
    }

    fn acl_editor_title(&self, collection: &str) -> String {
        format!("ACL-szerkesztő: {collection}")
    }
    fn acl_rules_title(&self) -> &'static str {
        "ACL-szabályok"
    }
    fn key_add(&self) -> &'static str {
        "Hozzáadás"
    }
    fn no_acl_rules(&self) -> &'static str {
        "Nincs ACL-szabály. Egy kollekción az [a] billentyűvel adhatsz hozzá."
    }
    fn label_collection(&self) -> &'static str {
        "Kollekció"
    }
    fn label_rules(&self) -> &'static str {
        "Szabályok"
    }
    fn label_type(&self) -> &'static str {
        "Típus"
    }
    fn acl_builtin(&self) -> &'static str {
        "beépített"
    }
    fn acl_custom(&self) -> &'static str {
        "egyéni"
    }
    fn rule_count(&self, count: usize) -> String {
        format!("{count} szabály")
    }
    fn no_rules_defined(&self) -> &'static str {
        "Nincs megadott szabály"
    }
    fn label_principal(&self) -> &'static str {
        "Jogosult"
    }
    fn label_permissions(&self) -> &'static str {
        "Jogosultságok"
    }
    fn rules_title(&self, count: usize) -> String {
        format!(" Szabályok ({count}) ")
    }
    fn no_rules_yet(&self) -> &'static str {
        "Még nincs szabály. Új: [n]."
    }
    fn add_rule_title(&self) -> &'static str {
        "Szabály hozzáadása"
    }
    fn change_hint(&self) -> &'static str {
        "(←/→: váltás)"
    }
    fn perm_read(&self) -> &'static str {
        "Olvasás"
    }
    fn perm_write(&self) -> &'static str {
        "Írás"
    }
    fn perm_admin(&self) -> &'static str {
        "Adminisztráció"
    }
    fn confirm_delete_acl(&self, collection: &str) -> String {
        format!("Biztosan TÖRLÖD a(z) „{collection}” kollekció ACL-jét?\nA kollekció visszakapja az alapértelmezett jogosultságokat.")
    }
    fn confirm_save_acl(&self, collection: &str, rules: usize) -> String {
        format!("Elmented a(z) „{collection}” kollekció ACL-jét?\n\n{rules} szabály lép életbe.")
    }
    fn acl_read_only(&self) -> &'static str {
        "Csak olvasható: az ACL szerkesztéséhez localhost-kapcsolat kell"
    }
    fn acl_uneditable(&self, collection: &str, reasons: &str) -> String {
        format!("A(z) „{collection}” ACL-je olyan szabályt tartalmaz, amelyet ez a szerkesztő még nem tud szerkeszteni: {reasons}")
    }
    fn principal_value_empty(&self) -> &'static str {
        "A jogosult értéke nem lehet üres"
    }
    fn add_a_rule(&self) -> &'static str {
        "Adj hozzá legalább egy szabályt"
    }

    fn select_collection_first(&self) -> &'static str {
        "Előbb válassz egy kollekciót!"
    }
    fn acl_needs_localhost(&self) -> &'static str {
        "Az ACL szerkesztéséhez localhost-kapcsolat kell"
    }
    fn refreshing(&self) -> &'static str {
        "Frissítés..."
    }
    fn refreshed(&self) -> &'static str {
        "Frissítve"
    }
    fn sort_applied(&self) -> &'static str {
        "Rendezés alkalmazva (Esc: törlés)"
    }
    fn filter_cleared(&self) -> &'static str {
        "Szűrő törölve"
    }
    fn tasks_cancelled(&self) -> &'static str {
        "Betöltés megszakítva – r: újratöltés"
    }
    fn loading_in_background(&self) -> &'static str {
        "Betöltés… (Esc: megszakítás)"
    }
    fn id_cannot_change(&self) -> &'static str {
        "Az _id nem módosítható"
    }
    fn unsaved_changes(&self) -> &'static str {
        "Mentetlen módosítások – Esc újra: elvetés, Ctrl+S: mentés"
    }
    fn edit_conflict(&self, fields: &str) -> String {
        format!("Közben más is módosította: {fields} – Ctrl+S újra: felülírás")
    }
    fn document_deleted_meanwhile(&self) -> &'static str {
        "A dokumentumot közben törölték; a szerkesztés itt maradt"
    }
    fn hidden_fields(&self, fields: &str) -> String {
        format!("Rejtett, a szerver kezeli: {fields}")
    }
    fn request_stopped(&self) -> &'static str {
        "Megszakítva"
    }
    fn index_create_stopped(&self) -> &'static str {
        "Megszakítva – ha a szerver addigra elkészítette, az index a listában látszik"
    }
    fn creating_index(&self) -> &'static str {
        "Index létrehozása… (Esc: megszakítás)"
    }
    fn exporting(&self, written: usize, total: usize) -> String {
        format!("Exportálás: {written} / {total} dokumentum… (Esc: megszakítás)")
    }
    fn acl_deleted(&self, collection: &str) -> String {
        format!("A(z) „{collection}” kollekció ACL-je törölve")
    }
    fn acl_not_found(&self) -> &'static str {
        "Az ACL nem található"
    }
    fn acl_saved(&self, collection: &str, rules: usize) -> String {
        format!("A(z) „{collection}” kollekció ACL-je elmentve ({rules} szabály)")
    }
    fn key_copied(&self) -> &'static str {
        "A kulcs a vágólapra került"
    }
    fn api_key_created(&self, name: &str) -> String {
        format!("A(z) „{name}” API-kulcs létrehozva")
    }
    fn api_key_revoked(&self, name: &str) -> String {
        format!("A(z) „{name}” kulcs visszavonva")
    }
    fn api_key_deleted(&self, name: &str) -> String {
        format!("A(z) „{name}” kulcs törölve")
    }
    fn key_not_found(&self) -> &'static str {
        "A kulcs nem található"
    }
    fn path_required(&self) -> &'static str {
        "Az útvonal nem lehet üres"
    }
    fn database_opened(&self, path: &str) -> String {
        format!("Adatbázis megnyitva: {path}")
    }
    fn database_created(&self, path: &str) -> String {
        format!("Adatbázis létrehozva: {path}")
    }
    fn opened_ok(&self) -> &'static str {
        "Sikeresen megnyitva"
    }
    fn created_ok(&self) -> &'static str {
        "Sikeresen létrehozva"
    }
    fn file_missing_use_create(&self) -> &'static str {
        "A fájl nem létezik – használd a „Létrehozás” módot."
    }
    fn file_exists_use_open(&self) -> &'static str {
        "A fájl már létezik – használd a „Megnyitás” módot."
    }
    fn no_connection(&self) -> &'static str {
        "Nincs aktív kapcsolat"
    }
    fn value_required(&self) -> &'static str {
        "Érték megadása kötelező"
    }
    fn id_required(&self) -> &'static str {
        "Az azonosító nem lehet üres"
    }
    fn bind_required(&self) -> &'static str {
        "A kötési cím nem lehet üres"
    }
    fn listener_created(&self, id: &str, replaced: bool, note: &str) -> String {
        {
            let action = if replaced {
                "lecserélve"
            } else {
                "hozzáadva"
            };
            format!("A(z) „{id}” listener {action}. {note}")
        }
    }
    fn listener_not_found(&self) -> &'static str {
        "A listener nem található"
    }
    fn json_object_required(&self) -> &'static str {
        "JSON-objektumot adj meg, pl. {\"év\": 2026}"
    }
    fn label_doc_id(&self) -> &'static str {
        "Dokumentum-azonosító"
    }
    fn label_if_exists(&self) -> &'static str {
        "Ha már létezik"
    }
    fn label_metadata_json(&self) -> &'static str {
        "Metaadat (JSON-objektum)"
    }
    fn label_text_fields(&self) -> &'static str {
        "További keresett mezők (vesszővel)"
    }
    fn label_context_fields(&self) -> &'static str {
        "Kontextusmezők a vektorhoz (vesszővel)"
    }
    fn label_dependencies(&self) -> &'static str {
        "Függőségek (vesszővel)"
    }
    fn label_cert_path(&self) -> &'static str {
        "TLS-tanúsítvány (PEM)"
    }
    fn label_key_path(&self) -> &'static str {
        "TLS privát kulcs (PEM)"
    }
    fn cert_path_required(&self) -> &'static str {
        "TLS-hez meg kell adni a tanúsítvány elérési útját"
    }
    fn key_path_required(&self) -> &'static str {
        "TLS-hez meg kell adni a privát kulcs elérési útját"
    }
    fn edit_listener_details(&self, id: &str) -> String {
        format!("A(z) „{}” listener módosítása (Tab: mezőváltás):", id)
    }
    fn listener_kept_disabled(&self) -> &'static str {
        "Letiltva maradt, ahogy korábban."
    }
    fn query_empty(&self) -> &'static str {
        "Üres a lekérdezés"
    }
    fn content_empty(&self) -> &'static str {
        "Üres a tartalom"
    }
    fn collection_name_required(&self) -> &'static str {
        "Kollekciónév megadása kötelező"
    }
    fn stats_refreshed(&self) -> &'static str {
        "Statisztika frissítve"
    }
    fn text_empty(&self) -> &'static str {
        "Üres a szöveg"
    }
    fn auto_embed_enabled(&self) -> &'static str {
        "Automatikus beágyazás bekapcsolva"
    }
    fn job_suffix(&self, job_id: &str) -> String {
        format!(" (job: {job_id})")
    }
    fn warning_suffix(&self, warning: &str) -> String {
        format!(" Figyelmeztetés: {warning}")
    }
    fn cache_stats_loaded(&self) -> &'static str {
        "Gyorsítótár-statisztika betöltve"
    }
    fn jobs_refreshed(&self) -> &'static str {
        "Jobok frissítve"
    }
    fn rag_collection_ready(
        &self,
        collection: &str,
        vector_created: bool,
        fulltext_created: usize,
        dimension: usize,
        provider: &str,
    ) -> String {
        {
            let vector = if vector_created {
                "létrehozva"
            } else {
                "már létezett"
            };
            format!("A(z) „{collection}” RAG-kollekció kész: vektorindex {vector}, {fulltext_created} fulltext index létrehozva ({dimension} dimenzió, {provider})")
        }
    }
    fn dimension_positive(&self) -> &'static str {
        "A dimenziónak 0-nál nagyobbnak kell lennie"
    }
    fn version_loaded_readonly(&self, version: u32) -> String {
        format!("A v{version} verzió betöltve (csak olvasható)")
    }
    fn unknown(&self) -> &'static str {
        "ismeretlen"
    }
    fn vector_index_created(&self, name: &str) -> String {
        format!("A(z) „{name}” index létrehozva")
    }
    fn rag_stats_line(
        &self,
        collection: &str,
        chunks: &dyn Display,
        documents: &dyn Display,
    ) -> String {
        format!("{collection}: {chunks} darab, {documents} forrásdokumentum")
    }

    fn action_label(&self, action: Action) -> &'static str {
        match action {
            Action::Quit => "Kilépés",
            Action::NextPane => "Következő panel",
            Action::PrevPane => "Előző panel",
            Action::Up => "Fel a listában",
            Action::Down => "Le a listában",
            Action::PageUp => "Előző oldal",
            Action::PageDown => "Következő oldal",
            Action::GoToStart => "A lista elejére",
            Action::GoToEnd => "A lista végére",
            Action::ClearFilter => "Szűrő törlése (ha van)",
            Action::CancelTasks => "Futó betöltés megszakítása",
            Action::OpenSearch => "Keresés",
            Action::OpenActions => "Műveletek menü",
            Action::OpenHelp => "Súgó",
            Action::ServerInfo => "Szerverinfó",
            Action::UpdateCheck => "Frissítés ellenőrzése",
            Action::Rag => "RAG és embedding",
            Action::Filter => "Vizuális szűrő",
            Action::Fulltext => "Fulltext keresés",
            Action::VectorSearch => "Vektorkeresés és -indexek",
            Action::AclRules => "ACL-szabályok",
            Action::Listeners => "Listenerek",
            Action::ApiKeys => "API-kulcsok",
            Action::ErrorDetails => "A hiba részletei (ha van hiba)",
            Action::RefreshCollections => "Kollekciólista frissítése",
            Action::Refresh => "Adatok újratöltése",
            Action::NextTheme => "Témaváltás",
            Action::InsertDocument => "Dokumentum beszúrása",
            Action::EditDocument => "Dokumentum szerkesztése",
            Action::DeleteDocument => "Dokumentum törlése",
            Action::CopyDocument => "Dokumentum másolása a vágólapra",
            Action::NextMatch => "Következő találat (Részletek)",
            Action::PrevMatch => "Előző találat (Részletek)",
            Action::DeleteCollection => "Kollekció törlése",
            Action::EditAcl => "A kollekció ACL-jének szerkesztése",
            Action::NewCollection => "Kollekció létrehozása",
            Action::RenameCollection => "Kollekció átnevezése",
            Action::Schema => "Séma (JSON Schema) szerkesztése",
            Action::Distinct => "Egy mező egyedi értékei (distinct)",
            Action::FuzzySearch => "Hasonlósági (fuzzy) keresés",
            Action::Transaction => "Tranzakció (indítás, commit, rollback)",
            Action::AdminCollections => "Kollekciók adminisztrálása (rejtett, védett)",
            Action::McpBrowser => "MCP-erőforrások és promptok",
            Action::BulkWrite => "Tömeges írás (update/delete/insert_many, upsert)",
            Action::Indexes => "Indexkezelés",
            Action::Query => "Lekérdezés (JSON)",
            Action::Export => "Kollekció exportálása",
            Action::Scripts => "IronRhai scriptek",
            Action::OpenDatabase => "Adatbázis megnyitása/létrehozása",
            Action::Connect => "Kapcsolat: szerver URL, API-kulcs",
        }
    }
    fn section_title(&self, section: Section) -> &'static str {
        match section {
            Section::Navigation => "Navigáció",
            Section::General => "Funkciók",
            Section::Documents => "Kollekciók és dokumentumok",
        }
    }
    fn help_title(&self) -> &'static str {
        "Súgó [j/k: görgetés]"
    }
    fn actions_title(&self) -> &'static str {
        "Műveletek"
    }
    fn help_menu_note(&self) -> &'static str {
        "A műveletek menü (a) és az ablakok saját billentyűit az ablak alján lévő sor mutatja."
    }
}
