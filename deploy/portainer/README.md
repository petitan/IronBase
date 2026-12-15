# IronBase MCP szerver Portaineren

A `deploy.sh` a Portainer API-n keresztül felépíti a szerver image-ét a Docker-gépen, és `ironbase` néven stackként futtatja. A Dockerfile a GitHub-kiadás `mcp-ironbase-server-linux` binárisát tölti le, és SHA-256-tal ellenőrzi.

| Fájl | Szerep |
|------|--------|
| `Dockerfile` | `ubuntu:24.04` + a kiadás binárisa (`IRONBASE_VERSION`, `IRONBASE_SHA256`), `/health` healthcheck, SIGTERM-es leállás |
| `docker-compose.yml` | a stack: port 8080, `ironbase-data` volume a `/data`-ban, `stop_grace_period: 90s` |
| `deploy.sh` | építés + stack létrehozása/frissítése + állapotellenőrzés |

## Használat

```bash
./deploy.sh            # frissítés: új image, a stack frissül, az adatok megmaradnak
./deploy.sh --reset    # MINDEN IronBase stack, konténer, image és volume törlése, ADATOSTUL, majd új telepítés
```

A kulcsokat a szkript rejtett bevitellel kéri be. Környezeti változóban is megadhatók:

| Változó | Jelentés |
|---------|----------|
| `PORTAINER_URL` | alapérték `http://192.168.2.211:9000` |
| `PORTAINER_API_KEY` | Portainer hozzáférési token (My account → Access tokens) |
| `IRONBASE_ADMIN_KEY` | új stackhez kötelező; frissítésnél üresen hagyva a stack meglévő kulcsa marad |
| `ENDPOINT_ID` | Portainer környezet; alapból az első Docker-környezet |
| `HEALTH_URL` | alapérték `http://<Portainer gép>:8080/health` |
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

## Konfiguráció

A szerver a `/data/config.toml`-t olvassa (`MCP_CONFIG`). Minta: [`mcp-server/config.example.toml`](../../mcp-server/config.example.toml). A volume-ba másolható például a Portainer konzolján át, vagy egy ideiglenes konténerrel.

⚠️ A `--reset` visszavonhatatlan: a `ironbase` nevű volume-okat és a konténerek által csatolt volume-okat is törli. A bind mountokat csak listázza, nem nyúl hozzájuk.
