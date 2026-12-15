# IronBase MCP szerver Portaineren

A `deploy.sh` a Portainer API-n keresztül felépíti a szerver image-ét a Docker-gépen, és `ironbase` néven stackként futtatja. A Dockerfile a GitHub-kiadás `mcp-ironbase-server-linux` binárisát tölti le, és SHA-256-tal ellenőrzi.

| Fájl | Szerep |
|------|--------|
| `Dockerfile` | `ubuntu:24.04` + a kiadás binárisa (`IRONBASE_VERSION`, `IRONBASE_SHA256`), `/health` healthcheck, SIGTERM-es leállás |
| `docker-compose.yml` | a stack: port 8080, `ironbase-data` volume a `/data`-ban, `stop_grace_period: 90s` |
| `deploy.sh` | építés + stack létrehozása/frissítése + állapotellenőrzés (csak x86-64 Docker-gépen: a kiadás szerverbinárisa x86-64) |

## Használat

```bash
./deploy.sh            # frissítés: új image, a stack frissül, az adatok megmaradnak
./deploy.sh --reset    # előbb építés, aztán az ironbase stack, konténer, image és volume törlése ADATOSTUL, majd új telepítés
```

A kulcsokat a szkript rejtett bevitellel kéri be. Környezeti változóban is megadhatók:

| Változó | Jelentés |
|---------|----------|
| `PORTAINER_URL` | alapérték `http://192.168.2.211:9000` |
| `PORTAINER_API_KEY` | Portainer hozzáférési token (My account → Access tokens) |
| `IRONBASE_ADMIN_KEY` | új stackhez kötelező; frissítésnél üresen hagyva a stack meglévő kulcsa marad |
| `ENDPOINT_ID` | Portainer környezet; alapból az első Docker-környezet |
| `HEALTH_URL` | alapérték `http://<a környezet Docker-gépe>:8080/health` (helyi socketnél a Portainer gépe) |
| `CONFIRM_DELETE=TOROL` | a `--reset` megerősítő kérdését átugorja |

Kell hozzá: `bash`, `curl`, `tar`, `python3`. A kulcsok privát fejlécfájlon át jutnak a `curl`-höz, a parancssorban nem látszanak.

## Új verzióra frissítés

1. A `Dockerfile`-ban írd át az `IRONBASE_VERSION`-t az új kiadásra, az `IRONBASE_SHA256`-ot pedig a kiadás `mcp-ironbase-server-linux` fájljának SHA-256-jára:
   ```bash
   curl -fsSL -o srv https://github.com/petitan/IronBase/releases/download/v1.0.XXX/mcp-ironbase-server-linux && sha256sum srv
   ```
2. `./deploy.sh` — az image-címkét (`ironbase-mcp:<verzió>`) a szkript a Dockerfile-ból veszi, a compose-fájlt nem kell kézzel módosítani.

## Admin kulcs cseréje adatvesztés nélkül

`./deploy.sh`, és a kérdésre add meg az új kulcsot (`openssl rand -hex 32`). Kézzel is mehet: Portainer → Stacks → `ironbase` → Editor → Environment variables → `IRONBASE_ADMIN_KEY` → **Update the stack**. Az adatok a volume-ban maradnak.

## Biztonság – olvasd el telepítés előtt

- **Config nélkül a szerver hitelesítés nélkül fut.** Ha a `/data/config.toml` hiányzik, a szerver a `0.0.0.0:8080`-on API-kulcs nélkül szolgálja ki az adatbázis-műveleteket; az `IRONBASE_ADMIN_KEY` csak az `admin_*` toolokat védi. Megbízhatatlan hálózaton ezt ne futtasd így: kapcsold be az API-kulcsot (lent), vagy korlátozd a 8080-as port elérését.
- **A Portainer-token HTTP-n titkosítatlanul megy.** Az alapértelmezett `PORTAINER_URL` `http://…:9000`; ha a hálózatot más is láthatja, használd a Portainer HTTPS-portját (`PORTAINER_URL=https://192.168.2.211:9443`).
- Egyszerre egy telepítés fusson: két párhuzamos futás egymás stack-beállítását (az admin kulcsot is) felülírhatja.

## Konfiguráció

A szerver a `/data/config.toml`-t olvassa (`MCP_CONFIG`). A `[server]` és a `[database]` szakasz kötelező. API-kulccsal védett minta:

```toml
[server]
host = "0.0.0.0"
port = 8080

[database]
path = "/data/ironbase_data.mlite"

[security]
require_api_key = true
```

Az API-kulcsokat az `admin_apikey_create` tool hozza létre, az admin kulccsal (`mcp-server/docs/ACL.md`). A fájl a volume-ba másolható például a Portainer konzolján át, vagy egy ideiglenes konténerrel; a config módosítása után a stacket újra kell indítani. (Az `mcp-server/config.example.toml` elavult, más sémájú – ne azt másold.)

⚠️ A `--reset` visszavonhatatlan. Csak azt törli, amit ez a stack hoz létre: az `ironbase` stacket, az `ironbase` compose-projekt konténereit és volume-jait, az `ironbase-mcp` konténert és `ironbase-mcp:*` image-eket, valamint a konténerei által csatolt volume-okat. Ami csak a nevében tartalmazza az „ironbase" szót, azt „not ours, not touched" sorként listázza, de nem törli; a bind mountokat sem. Törlés előtt bekéri a kulcsot és felépíti az új image-et, így sikertelen build után a régi telepítés megmarad.
