# IronBase TUI

Terminálos felület (TUI) az IronBase NoSQL adatbázishoz.

> [English version](../README.md)

## Telepítés

```bash
# Release build
cargo build --release -p tuti-tui

# A bináris itt lesz:
./target/release/tuti-tui
```

A kiadásokban (GitHub Releases) előre lefordított bináris is van: `ironbase-tui-linux`, `ironbase-tui-macos`,
`ironbase-tui-windows.exe`.

## Használat

```bash
# Alapértelmezett (http://127.0.0.1:8080)
tuti-tui

# Távoli szerver
tuti-tui --url https://192.168.0.136:8080/mcp

# Self-signed tanúsítvány elfogadása
tuti-tui --url https://192.168.0.136:8080/mcp --insecure

# API-kulccsal
tuti-tui --url https://192.168.0.136:8080/mcp -k sk-xxx --insecure

# API-kulcs környezeti változóból
IRONBASE_API_KEY=sk-xxx tuti-tui --url https://192.168.0.136:8080/mcp --insecure

# Helyi adatbázis a TUI által indított szerverfolyamaton át (stdio)
tuti-tui --server ./mcp-ironbase-server mydata.mlite
```

## Parancssori kapcsolók

A `tuti-tui --help` kimenete (angolul):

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

A `--insecure` értéke elhagyható: a `--insecure=false` erre a futásra kikapcsolja a konfiguráció
`mcp_insecure` beállítását (környezeti változó: `MCP_INSECURE`). Elsőbbség: parancssori kapcsoló >
környezeti változó > konfigurációs fájl > alapérték. Kilépési kód: 0 normál kilépésnél, 1 hibánál, 2 hibás
használatnál vagy terminál nélkül.

Az API-kulcsok kezelése (`Shift+K`, `IRONBASE_ADMIN_KEY`) csak helyi kapcsolaton működik (`localhost`,
loopback cím vagy stdio): az admin kulcs soha nem megy más gépre. A létrehozott kulcsot az ablak egyszer
mutatja meg (`c` másolja), fájlba nem íródik.

## Billentyűparancsok

Az alábbi táblázatok a billentyűtáblából (`src/keymap.rs`) készülnek, ahogy a súgó (`?`) is, így pontosan azt
mutatják, amit a billentyűk tesznek. Ha egy billentyű az adott állapotban nem érvényes, a következő azonos
billentyűs sor jut szóhoz (`e`: hibánál a hiba részletei, különben szerkesztés; `Esc`: futó betöltésnél
megszakítás, különben a szűrő törlése). A nagybetű Shifttel és CapsLockkal is működik.

<!-- BEGIN GENERATED KEYS: UPDATE_README=1 cargo test -p tuti-tui readme -->

### Navigáció

| Billentyű | Művelet |
|-----|--------|
| `Tab` | Következő panel |
| `Shift+Tab` | Előző panel |
| `↑` / `k` | Fel a listában |
| `↓` / `j` | Le a listában |
| `PgUp` | Előző oldal |
| `PgDn` | Következő oldal |
| `Home` / `g` | A lista elejére |
| `End` / `Shift+G` | A lista végére |
| `Esc` | Szűrő törlése (ha van) |

### Funkciók

| Billentyű | Művelet |
|-----|--------|
| `Esc` | Futó betöltés megszakítása |
| `Ctrl+C` / `q` | Kilépés |
| `/` | Keresés |
| `a` | Műveletek menü |
| `?` | Súgó |
| `f` | Vizuális szűrő |
| `Shift+F` | Fulltext keresés |
| `Shift+V` | Vektorkeresés és -indexek |
| `Shift+E` | RAG és embedding |
| `r` | Adatok újratöltése |
| `Shift+R` | Kollekciólista frissítése |
| `e` | A hiba részletei (ha van hiba) |
| `t` | Témaváltás |
| `Shift+I` | Szerverinfó |
| `Shift+U` | Frissítés ellenőrzése |
| `Shift+K` | API-kulcsok |
| `Shift+A` | ACL-szabályok |
| `Shift+L` | Listenerek |

### Kollekciók és dokumentumok

| Billentyű | Művelet |
|-----|--------|
| `i` | Dokumentum beszúrása |
| `e` | Dokumentum szerkesztése |
| `d` | Dokumentum törlése |
| `y` | Dokumentum másolása a vágólapra |
| `n` | Következő találat (Részletek) |
| `Shift+N` | Előző találat (Részletek) |
| `Shift+D` | Kollekció törlése |
| `Shift+P` | A kollekció ACL-jének szerkesztése |

### Műveletek (`a`)

| Billentyű | Művelet |
|-----|--------|
| `a` majd `i` | Dokumentum beszúrása |
| `a` majd `e` | Dokumentum szerkesztése |
| `a` majd `d` | Dokumentum törlése |
| `a` majd `y` | Dokumentum másolása a vágólapra |
| `a` majd `c` | Kollekció létrehozása |
| `a` majd `n` | Kollekció átnevezése |
| `a` majd `m` | Séma (JSON Schema) szerkesztése |
| `a` majd `u` | Egy mező egyedi értékei (distinct) |
| `a` majd `z` | Hasonlósági (fuzzy) keresés |
| `a` majd `w` | Tömeges írás (update/delete/insert_many, upsert) |
| `a` majd `t` | Tranzakció (indítás, commit, rollback) |
| `a` majd `a` | Kollekciók adminisztrálása (rejtett, védett) |
| `a` majd `p` | MCP-erőforrások és promptok |
| `a` majd `Shift+D` | Kollekció törlése |
| `a` majd `x` | Indexkezelés |
| `a` majd `r` | Lekérdezés (JSON) |
| `a` majd `f` | Vizuális szűrő |
| `a` majd `o` | Kollekció exportálása |
| `a` majd `s` | IronRhai scriptek |
| `a` majd `b` | Adatbázis megnyitása/létrehozása |
| `a` majd `k` | Kapcsolat: szerver URL, API-kulcs |

A műveletek menü (a) és az ablakok saját billentyűit az ablak alján lévő sor mutatja.

<!-- END GENERATED KEYS -->

### Részletek panel

A `j`/`k`, `↑`/`↓` és `PgUp`/`PgDn` görgeti a dokumentumot, és az utolsó soránál megáll (az alsó keret mutatja
a látható sorokat); a `g`/`G`, `Home`/`End` az elejére és az utolsó oldalára ugrik. A `/` keres a
dokumentumban, és az első találatra ugrik, az `n`/`N` a következőre / előzőre lép (az aktuális aláhúzva).

### Ablakok

| Megnyitás | Az ablakban |
|-----------|-------------|
| `a`, majd `x` | Indexkezelés. Az új index űrlapja (`n`) B+ tree, fulltext vagy fuzzy indexet hoz létre (`Ctrl+T` vált): B+ tree egy- vagy többmezős, egyedi, ritka (sparse); fulltext nyelv, legkisebb szóhossz, ékezetfüggetlenség; fuzzy algoritmus és küszöb (0–1). A `Tab` a mezők között lép, a `Space` kapcsolja vagy lépteti a kijelölt opciót |
| `Shift+I` | Szerverinformációk (a `ping` válaszidejével; az `m` megnyitja az MCP-erőforrásokat és -promptokat); a Karbantartás rész a tárhely-pazarlást mutatja, a `p` checkpointot futtat (`db_checkpoint`), a `c` tömörítést (`db_compact`, háttérjob, megerősítés után), az `r` újratölt és újra lekéri a jobot (csak localhoston) |
| `Shift+K` | API-kulcsok kezelése |
| `Shift+A` | ACL-szabályok: `Enter` megtekintés, `e` szerkesztés, `d` törlés; a `c` törli a már nem létező kollekciók szabályait (`acl_cleanup`, megerősítés után; a rejtett kollekció létezőnek számít). A módosítás csak helyi szerveren megy |
| `Shift+V` | Vektorkeresés, vektorindex létrehozása és listája (a `Tab` fület vált). Az új index űrlapja: `↑`/`↓` lép a mezők között (név, dimenzió, metrika, `max_vectors`, HNSW `m`, `ef_construction`, `ef_search`; a szerver alapértékeiről indulnak, a `max_vectors` 100000 a RAM-ból számolt felső korlátot jelenti), a `Space` metrikát vált |
| `Shift+F` | Fulltext keresés (`fulltext_search`) a kollekció fulltext-indexelt mezőin: `Tab` mező, `Ctrl+F` minden mező egyszerre, `Ctrl+O` bármelyik szó (OR, a szerver alapértéke) / minden szó (AND), `Ctrl+G` az AND keresés hatóköre (dokumentumon / egy darabon belül), `Ctrl+T` kiemelt részletek az előnézet helyett, `Ctrl+N` a legkisebb pontszám mezője; a `Ctrl+R` megmutatja, hogyan bontja a mező indexe a lekérdezést (`fulltext_analyze`) |
| `Shift+E` | RAG és beágyazás (a többi fülön a `Tab` fület vált). Keresés fül (`search`): a `Tab` a lekérdezés, a limit és a metaadat-szűrő (JSON, pl. `{"year": 2026}`; üres: nincs) között lép, a `Ctrl+B` a dokumentumok helyett egyetlen hivatkozásjelölt kontextusblokkot kér, a `Ctrl+G` a diagnosztikát, a `Ctrl+D` sorrendben betölti a kijelölt dokumentum összes darabját (`rag_chunks_load`; `↑`/`↓`, `PgUp`/`PgDn` görget, `Esc` vissza a találatokhoz). Modellek fül: az `e` megnyitja a kijelölt szolgáltató auto-embedding űrlapját (forrás- és célmező, várt dimenzió — 0: a szolgáltatóé —, meglévő vektorok megtartása, darabolási mód darabmérettel és átfedéssel; a kollekció konfigurációjáról indul, `↑`/`↓` lép, `Space` vált, `Enter` bekapcsol). A modell mindig a szolgáltatóé: a nevét a szerver tárolja. Az állapotdoboz a tárolt vektorok modelljét, dimenzióját és darabolását, a futó újrabeágyazás árnyékmezőjét, és azt mutatja, miért kell a konfigurációval foglalkozni |
| `a`, majd `z` | Fuzzy (hasonlósági) keresés (`fuzzy_search`) a kollekció fuzzy-indexelt mezőin: `Tab` mező, `Ctrl+G` algoritmus (az indexé, `jaro_winkler`, `levenshtein`, `damerau_levenshtein`), `Ctrl+N` a küszöb mezője (üres: az indexé; 0–1), `Ctrl+T` az egyező érték kiemelve |
| `a`, majd `s` | IronRhai scriptek. A listában az `s` a kijelölt script futási statisztikáját mutatja (`script_stats`), a `h` a történetét: számjegyekkel verziószám írható, az `Enter` csak olvashatóan megnyitja azt a verziót (`script_version_get`, a történetben listázottnál régebbit is; `Esc` törli a számot), az `r` visszaáll a kijelöltre. Ha csak a címkék változnak, a mentés megtartja a verziót (`script_tags_add` / `script_tags_remove`); a kód, a leírás vagy a név változása új verziót ment |
| `a`, majd `b` | Adatbázis megnyitása / váltása (HTTP-n előbb rákérdez: a váltás a szerver minden kliensére hat) |
| `a`, majd `n` | A kijelölt kollekció átnevezése (a szerver vele viszi az indexeit, ACL-bejegyzéseit és RAG-konfigurációját) |
| `a`, majd `m` | A kijelölt kollekció JSON Schemájának szerkesztése (Ctrl+S ment; üres szöveg vagy `null` törli) |
| `a`, majd `u` | Egy mező különböző értékei (`distinct`) az aktív szűrővel; pontozott név is megy |
| `a`, majd `w` | Tömeges írás: `update_many`, `delete_many`, `insert_many` vagy upsert (`update_one`); a szűrő az aktív szűrőről indul. `Ctrl+G` művelet, `Ctrl+O` mező, `Ctrl+U` upsert; a `Ctrl+S` előbb megszámolja a dokumentumokat, és csak megerősítés után ír (a Mégse az alapértelmezett) |
| `a`, majd `t` | Tranzakció: `b` indítás; amíg nyitva van, a dokumentum beszúrása, szerkesztése és törlése bele kerül (a fejléc `[TX #id: írások]`-at mutat, a böngésző a commitig a régi állapotot). `c` commit, `a` visszagörgetés (írások esetén előbb rákérdez), `r` a szerver írászárának frissítése. A tömeges írást, más adatbázis megnyitását és máshová kapcsolódást a végéig elutasítja; kilépéskor visszagörgeti |
| `a`, majd `a` | Kollekciók adminisztrációja (beállított `IRONBASE_ADMIN_KEY` és helyi szerver): minden kollekció, a rejtettek is, a jelzőikkel. Az `n` rendszerkollekciót hoz létre, az `s` / `p` / `h` a kijelölt rendszer- / védett / rejtett jelzőjét kapcsolja, a `D` védettként is eldobja (a nevét be kell gépelni), az `r` újratölt. A fő kollekciólista követi a változásokat |
| `a`, majd `p` | MCP-erőforrások és -promptok (a szerverinformációkban az `m` is): a `Tab` listát vált, az `Enter` beolvas egy erőforrást vagy lekér egy promptot (előbb az argumentumait kéri; `*` jelöli a kötelezőt), a `j`/`k` görgeti a szöveget, az `y` másolja, az `Esc` visszalép |
| `a`, majd `k` | Kapcsolat: szerver URL, API-kulcs, TLS-ellenőrzés (HTTP; erre a munkamenetre, a konfigurációs fájl nem változik) |

Ha induláskor a HTTP-kapcsolat nem jön létre, a kapcsolódási képernyő nyílik meg a hibával és az aktuális
beállításokkal (a kulcs maszkolva): javítsd az URL-t vagy a kulcsot és nyomj Entert, vagy Esc-kel folytasd
kapcsolat nélkül. A sikertelen kapcsolódási kísérlet megtartja a régi kapcsolatot.

## Nyelv

A felület ékezetes magyar vagy angol.

- A `config.toml`-ban `language = "hu"` vagy `"en"` választja ki (kis- és nagybetű mindegy); erre a futásra a `--lang` is.
- Ha nincs megadva, a rendszer nyelvét követi: az első beállított `LC_ALL`, `LC_MESSAGES`, `LANG` változót. `hu`-val kezdődő értéknél magyar, minden másnál angol (a `C` és a hiányzó locale is, például konténerben vagy Windows-szolgáltatásban).
- Ismeretlen érték esetén a rendszer nyelve marad, és figyelmeztetés kerül a naplóba; a konfiguráció többi része betöltődik.

Minden szöveg le van fordítva: a fejléc, a parancssáv, a panelek, az ablakok, az állapot- és hibaüzenetek. A
szervertől jövő üzenet úgy jelenik meg, ahogy a szerver küldte.

## Szövegszerkesztés

Minden szövegmező ugyanazokat a szerkesztőbillentyűket használja.

### Egysoros mezők

Keresés, szűrő, nevek, útvonalak, a lekérdező vektor, az API-kulcs neve, a listener mezői, a RAG mezői.

| Billentyű | Művelet |
|-----------|---------|
| `←` / `→` | Kurzor mozgatása |
| `Home` / `End`, `Ctrl+A` / `Ctrl+E` | A mező eleje / vége |
| `Backspace` / `Delete` | Törlés a kurzor előtt / alatt |
| `Ctrl+U` / `Ctrl+K` | Törlés az elejéig / a végéig |
| `Ctrl+W` | A kurzor előtti szó törlése |

A hosszú érték görgetve fér el a mezőben; a terminál saját kurzora mutatja, hova írsz. Kivételek: a fulltext- és a RAG-keresésben a `Ctrl+J` / `Ctrl+K` a találatok között lép (RAG-ban csak, amíg van találat), a vektorkeresésben a `j` / `k` és a nyilak.

### Többsoros szerkesztők

A dokumentumszerkesztő (beszúrás / szerkesztés), a lekérdezés-szerkesztő, az IronRhai script kódja és a RAG import tartalma. A fenti billentyűk az aktuális sorban működnek, és ezen felül:

| Billentyű | Művelet |
|-----------|---------|
| `Enter` | Új sor (lekérdezés-szerkesztőben találatok mellett: szűrőként alkalmazza őket; RAG importnál: az import indítása) |
| `Tab` | Két szóköz (script-szerkesztőben: következő mező) |
| `↑` / `↓`, `PgUp` / `PgDn` | Előző / következő sor, 10 sor |
| `Ctrl+Home` / `Ctrl+End` | A szöveg eleje / vége |
| `Ctrl+S` | Mentés (dokumentum), futtatás (lekérdezés), mentés és futtatás (script) |

Lekérdezés-szerkesztő: a `Ctrl+G` vált a `find` szűrő és az aggregációs pipeline (`aggregate`, saját sablonokkal; ott az Enter új sor, és nincs explain) között, `Ctrl+E` explain, `Ctrl+O` a `find` opciói (projekció, rendezés, index hint; Tab / Shift+Tab lép köztük, Enter futtat), `Ctrl+T` sablonok, `Ctrl+J` / `Ctrl+K` a találatok között lép. A sor eleji Backspace és a sor végi Delete összevonja a sorokat; a hosszú sor oldalra görget.

### Beillesztés

A terminál bracketed paste módja be van kapcsolva: a beillesztett szöveg egyben érkezik, és csak a fókuszált mezőbe kerül.

- A többsoros szerkesztő megtartja a sorokat.
- Az egysoros mező egy sort kap: a sortörések (`\n`, `\r\n`, `\r`) és a tabulátorok szóközzé válnak.
- A számmezők (vektordimenzió, `max_vectors` és a HNSW-paraméterek, fulltext legkisebb szóhossz, RAG darabméret és átfedés) a számjegyeket veszik át.
- Az új kollekció neve csak a névben megengedett karaktereket tartja meg.
- Ha nincs fókuszált szövegmező vagy nyitott ablak, a beillesztés elvész: a beillesztett karakterek soha nem parancsok.

Windowson a konzol billentyűleütésekként adja át a beillesztést, ezért ott a fenti szabályok nem érvényesek.

## HTTPS beállítás mkcert-tel

A `mkcert` eszközzel létrehozott tanúsítványok megbízhatóak lesznek a helyi gépen, nem kell `--insecure` flag.

### mkcert telepítés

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

### CA telepítés és tanúsítvány generálás

```bash
# Root CA telepítése a rendszer trust store-ba (egyszer kell)
mkcert -install

# Tanúsítvány generálás az MCP szerverhez
cd /path/to/mcp-server
mkcert -key-file key.pem -cert-file cert.pem localhost 127.0.0.1 ::1 192.168.0.136

# Több hostname/IP is megadható:
mkcert -key-file key.pem -cert-file cert.pem \
    localhost 127.0.0.1 ::1 \
    192.168.0.136 myserver.local
```

### MCP szerver config.toml

```toml
[tls]
enabled = true
cert_file = "./cert.pem"
key_file = "./key.pem"
```

### Használat mkcert tanúsítvánnyal

```bash
# Nem kell --insecure, mert a CA megbízható
tuti-tui --url https://localhost:8080/mcp

# Távoli gép esetén (ha a CA telepítve van ott is)
tuti-tui --url https://192.168.0.136:8080/mcp
```

### WSL2 / Cross-machine használat

Ha a szerver WSL2-ben fut és Windows-ról csatlakozol:

```bash
# WSL2-ben generáld a cert-et a Windows IP-vel is
mkcert -key-file key.pem -cert-file cert.pem localhost 127.0.0.1 172.19.152.126

# Windows-on telepítsd a mkcert CA-t
# (másold át a ~/.local/share/mkcert/rootCA.pem fájlt és importáld)
```

Ha nem akarod a CA-t telepíteni, használd az `--insecure` flaget:

```bash
tuti-tui --url https://192.168.0.136:8080/mcp --insecure
```

## Konfiguráció

A konfiguráció helye: `~/.config/ironbase-tui/config.toml` (Linux/macOS) vagy `%APPDATA%\ironbase-tui\config.toml` (Windows); a `--config` felülírja, a `--no-save` mellett kilépéskor nem íródik.

```toml
# Alapértelmezett MCP szerver URL
mcp_url = "http://127.0.0.1:8080"

# API-kulcs (opcionális)
mcp_api_key = "sk-your-key"

# Self-signed tanúsítvány elfogadása
mcp_insecure = false

# Téma: "Claude", "Dark", "Light", "Ocean"
theme = "Claude"

# A felület nyelve: "hu" vagy "en"; ha nincs megadva: a rendszeré (LANG)
language = "hu"
```

Mind a négy téma minden szövegszíne WCAG AA kontrasztú (4,5:1) a hátterén. Ha a `NO_COLOR` környezeti változó
be van állítva (bármilyen nem üres értékre, lásd https://no-color.org), a TUI színek nélkül rajzol; a kijelölt
sor megtartja a `▶` jelét, a választott gomb vagy opció a `[szögletes zárójelet]`.

## Naplózás

A TUI csak fájlba naplóz (a terminálra soha): `~/.local/state/ironbase-tui/tuti-tui.log` (Linux), `~/Library/Application Support/ironbase-tui/tuti-tui.log` (macOS) vagy `%LOCALAPPDATA%\ironbase-tui\tuti-tui.log` (Windows). A `--log-file <útvonal>` felülírja a helyét.

| Beállítás | Érték |
|-----------|-------|
| Szint | Alapból `info`; a `TUTI_TUI_LOG=debug` (off/error/warn/info/debug/trace) felülírja |
| Tartalom | Indulás, kapcsolódás, minden MCP-toolhívás (név, időtartam, eredmény), az állapotsorban megjelenő hibák (az ablakon belül megjelenő hibák még nem kerülnek a naplóba), konfiguráció betöltése/mentése, leállás |
| Titkok | Az API-kulcs, az admin kulcs és a fejlécek soha nem kerülnek a naplóba; a tool-argumentumok csak `debug` szinten, a titkos mezők maszkolva (a név tartalmazza: `password`, `secret`, `token`, `authorization`, `apikey`, `adminkey`, `credential`, vagy `key`-re végződik; kis-/nagybetű, `_` és `-` nem számít) |
| Hibaszöveg | Kiírás előtt tisztítva: az API-kulcs, az admin kulcs és a munkamenetben létrehozott kulcs mindenhol maszkolva (a 6 karakternél rövidebb értékeket nem követi); az URL-ekből a séma, a gép és az útvonal marad, a felhasználói adat és a lekérdezési rész maszkolva; a vezérlőkarakterek escape-elve (`\n`). Az URL útvonalában lévő titkot nem ismeri fel |
| Méret | 5 MB fölött a fájl `tuti-tui.log.1`-re forog (egy előző generáció marad), induláskor és futás közben is. Ha a forgatás nem sikerül, a naplózás a jelenlegi fájlban folytatódik. Egy fájlon osztozó két TUI-folyamat nincs összehangolva: az élő fájlból nem vész el sor, de az előző generáció korábban lecserélődhet |
| Jogosultság | Unixon `0600`, az előző generációé is |

## Architektúra

```
ironbase-tui/
├── src/
│   ├── main.rs          # CLI, terminál-előkészítés
│   ├── lib.rs           # Könyvtár-gyökér (minden, ami nem a bináris)
│   ├── runtime.rs       # Eseményhurok: billentyűk, háttérkérések, óraütés
│   ├── app.rs           # Alkalmazásállapot, MCP-hívások
│   ├── keymap.rs        # A főképernyő és a műveletek menü billentyűtáblája
│   ├── export.rs        # Export JSON-ba / CSV-be
│   ├── config.rs        # config.toml betöltése / mentése
│   ├── logging.rs       # Fájlnapló, titkok maszkolása
│   ├── theme.rs         # Színtémák
│   ├── db.rs            # Típusos MCP-hívások (ironbase-mcp-types)
│   ├── i18n/            # Szövegek: Messages trait, hu.rs, en.rs
│   ├── handlers/        # Billentyű- és beillesztéskezelők, ablakonként
│   ├── state/           # Ablakállapotok (szűrő, lekérdezés, script, RAG, …)
│   ├── modals/          # Ablakok kirajzolása
│   ├── panes/           # Kollekciók, dokumentumok, részletek panel
│   ├── ui/              # Fejléc, parancssáv, elrendezés
│   ├── widgets/         # TextInput (egysoros), TextArea (többsoros)
│   ├── mcp/             # MCP-kliens: JSON-RPC, HTTP / stdio
│   ├── readme_keys.rs   # Teszt: a README-k billentyűlistája = a billentyűtábla
│   └── testing.rs       # Ál-MCP-szerver a tesztekhez
└── Cargo.toml
```

## Követelmények

- Futó MCP szerver (`mcp-ironbase-server`)
- Terminál UTF-8 támogatással
- Legalább 80x24 karakteres terminál

## Kapcsolódó projektek

- [ironbase-core](../../ironbase-core/) – Rust motor
- [mcp-server](../../mcp-server/) – MCP protokoll szerver
- [ironbase-bridge](../../ironbase-bridge/) – STDIO–HTTP híd a Claude Desktophoz
