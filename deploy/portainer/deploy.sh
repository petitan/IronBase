#!/usr/bin/env bash
# Build the IronBase MCP server image on a Portainer-managed Docker host and
# run it as the "ironbase" stack, through the Portainer API.
#
#   ./deploy.sh            upgrade: rebuild the image, update the stack, keep the data
#   ./deploy.sh --reset    build first, then delete the IronBase stack, its containers,
#                          images and volumes (DATA INCLUDED, after typing TOROL), then deploy fresh
#
# Environment (prompted for when unset; keys are read without echo):
#   PORTAINER_URL        default http://192.168.2.211:9000
#   PORTAINER_API_KEY    Portainer access token (My account -> Access tokens)
#   IRONBASE_ADMIN_KEY   required for a new stack; on upgrade empty keeps the stack's key
#   ENDPOINT_ID          Portainer environment id (default: the first Docker one)
#   HEALTH_URL           default http://<Docker host of the endpoint>:8080/health
#   CONFIRM_DELETE=TOROL skips the --reset prompt
#
# Needs bash, curl, tar and python3. Keys go to curl through a private header
# file, never on the command line.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
STACK_NAME="ironbase"
RESET=0
case "${1:-}" in
    "") ;;
    --reset) RESET=1 ;;
    *) echo "Usage: $0 [--reset]" >&2; exit 2 ;;
esac

PORTAINER_URL="${PORTAINER_URL:-http://192.168.2.211:9000}"
PORTAINER_URL="${PORTAINER_URL%/}"
if [[ -z "${PORTAINER_API_KEY:-}" ]]; then
    read -r -s -p "Portainer API key: " PORTAINER_API_KEY || true; echo
fi
[[ -n "$PORTAINER_API_KEY" ]] || { echo "No Portainer API key." >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
chmod 700 "$WORK"
printf 'X-API-Key: %s\n' "$PORTAINER_API_KEY" > "$WORK/headers"

# api METHOD PATH [curl args...] -> body on stdout; fails on HTTP >= 400.
# MAX_TIME (seconds, default 120) bounds the whole request; GONE_OK=1 accepts 404.
api() {
    local method="$1" path="$2"; shift 2
    local code
    code=$(curl -sS --connect-timeout 10 --max-time "${MAX_TIME:-120}" -o "$WORK/body" \
        -w '%{http_code}' -X "$method" -H @"$WORK/headers" "$@" \
        "$PORTAINER_URL$path") || { echo "Request failed: $method $path" >&2; return 1; }
    if [[ "${GONE_OK:-0}" == 1 && "$code" == 404 ]]; then
        return 0
    fi
    if (( code >= 400 )); then
        echo "HTTP $code: $method $path" >&2
        cat "$WORK/body" >&2; echo >&2
        return 1
    fi
    cat "$WORK/body"
}

# json EXPR: evaluate a Python expression over the JSON on stdin (as `d`)
json() { python3 -c "import json,sys; d=json.load(sys.stdin); r=($1); print(r if isinstance(r,str) else json.dumps(r))"; }

VERSION=$(sed -n 's/^ARG IRONBASE_VERSION=v\{0,1\}\(.*\)$/\1/p' "$HERE/Dockerfile")
[[ -n "$VERSION" ]] || { echo "IRONBASE_VERSION not found in Dockerfile." >&2; exit 1; }
IMAGE="ironbase-mcp:$VERSION"

echo "1/6 Portainer: $PORTAINER_URL"
status=$(api GET /api/status)
json '"    Portainer " + d.get("Version", "?")' <<< "$status"

echo "2/6 Docker environment"
if [[ -z "${ENDPOINT_ID:-}" ]]; then
    endpoints=$(api GET /api/endpoints)
    ENDPOINT_ID=$(json 'next((str(e["Id"]) for e in d if e.get("Type") in (1, 2)), "")' <<< "$endpoints")
fi
[[ -n "$ENDPOINT_ID" ]] || { echo "No Docker environment in Portainer." >&2; exit 1; }
DOCKER="/api/endpoints/$ENDPOINT_ID/docker"
endpoint=$(api GET "/api/endpoints/$ENDPOINT_ID")
info=$(api GET "$DOCKER/info")
ARCH=$(json 'd.get("Architecture", "")' <<< "$info")
echo "    endpoint $ENDPOINT_ID ($ARCH)"
# The release ships a single x86-64 Linux server binary.
[[ "$ARCH" == "x86_64" || "$ARCH" == "amd64" ]] || {
    echo "The Docker host is $ARCH; the release binary is x86-64 only." >&2; exit 1; }
# Default health host: the endpoint's Docker host when it is remote (tcp://), else Portainer's.
host=$(json '(d.get("URL") or "").split("://", 1)[1].split(":")[0].split("/")[0] if (d.get("URL") or "").startswith("tcp://") else ""' <<< "$endpoint")
if [[ -z "$host" ]]; then host="${PORTAINER_URL#*://}"; host="${host%%[:/]*}"; fi
HEALTH_URL="${HEALTH_URL:-http://$host:8080/health}"

echo "3/6 Existing IronBase"
api GET "/api/stacks" > "$WORK/stacks.json"
api GET "$DOCKER/containers/json?all=1" > "$WORK/containers.json"
api GET "$DOCKER/images/json" > "$WORK/images.json"
api GET "$DOCKER/volumes" > "$WORK/volumes.json"
python3 - "$WORK" "$ENDPOINT_ID" "$STACK_NAME" > "$WORK/found.json" <<'PY'
# Owned = exactly what this stack creates: the stack by name, its compose project
# (containers and volumes), the ironbase-mcp container and image, and the volumes
# those containers mount. Anything else that merely mentions "ironbase" is only listed.
import json, sys, os
work, endpoint, name = sys.argv[1], int(sys.argv[2]), sys.argv[3]
load = lambda n: json.load(open(os.path.join(work, n)))
mentions = lambda s: "ironbase" in (s or "").lower()
project = lambda o: (o.get("Labels") or {}).get("com.docker.compose.project") == name
stacks = [{"id": s["Id"], "name": s["Name"]} for s in load("stacks.json")
          if s.get("EndpointId") == endpoint and s.get("Name") == name]
containers, volumes, binds, other = [], set(), [], []
for c in load("containers.json"):
    names = c.get("Names") or []
    if project(c) or "/ironbase-mcp" in names:
        containers.append({"id": c["Id"], "name": (names or ["?"])[0]})
        for m in c.get("Mounts") or []:
            if m.get("Type") == "volume":
                volumes.add(m["Name"])
            elif m.get("Type") == "bind":
                binds.append(m.get("Source"))
    elif mentions(" ".join(names)) or mentions(c.get("Image")):
        other.append("container " + (names or ["?"])[0])
images = []
for i in load("images.json"):
    tags = i.get("RepoTags") or []
    if any(t.startswith("ironbase-mcp:") for t in tags):
        images.append({"id": i["Id"], "name": ",".join(tags)})
    elif any(mentions(t) for t in tags):
        other.append("image " + ",".join(tags))
for v in load("volumes.json").get("Volumes") or []:
    if project(v):
        volumes.add(v["Name"])
    elif v["Name"] not in volumes and mentions(v["Name"]):
        other.append("volume " + v["Name"])
other = [o for o in other if not (o.startswith("volume ") and o[7:] in volumes)]
json.dump({"stacks": stacks, "containers": containers, "images": images,
           "volumes": sorted(volumes), "binds": binds, "other": other}, sys.stdout)
PY
python3 - "$WORK/found.json" <<'PY'
import json, sys
f = json.load(open(sys.argv[1]))
for kind in ("stacks", "containers", "images"):
    for x in f[kind]:
        print(f"    {kind[:-1]}: {x['name']}")
for v in f["volumes"]:
    print(f"    volume: {v}")
for b in f["binds"]:
    print(f"    WARNING bind mount (not touched): {b}")
for o in f["other"]:
    print(f"    not ours, not touched: {o}")
if not any(f[k] for k in ("stacks", "containers", "images", "volumes", "other")):
    print("    none")
PY

STACK_ID=$(json 'next((str(s["id"]) for s in d["stacks"] if s["name"] == "'"$STACK_NAME"'"), "")' < "$WORK/found.json")

if (( RESET )); then
    if [[ "${CONFIRM_DELETE:-}" != "TOROL" ]]; then
        echo
        echo "--reset deletes the stack, containers, images and volumes listed above (not the"
        echo "'not ours' lines), THE DATABASE INCLUDED. This cannot be undone."
        read -r -p "Type TOROL to delete: " answer || true
        [[ "${answer:-}" == "TOROL" ]] || { echo "Not deleted; stopping." >&2; exit 1; }
    fi
fi

# Everything that can fail is done before anything is deleted: the key, then the build.
if [[ -z "${IRONBASE_ADMIN_KEY:-}" ]]; then
    if [[ -n "$STACK_ID" ]] && (( ! RESET )); then
        read -r -s -p "IronBase admin key (empty keeps the current one): " IRONBASE_ADMIN_KEY || true; echo
    else
        read -r -s -p "IronBase admin key (new stack, required): " IRONBASE_ADMIN_KEY || true; echo
        [[ -n "$IRONBASE_ADMIN_KEY" ]] || { echo "A new stack needs an admin key." >&2; exit 1; }
    fi
fi

echo "4/6 Build $IMAGE"
tar -C "$HERE" -cf "$WORK/context.tar" Dockerfile
MAX_TIME=1800 api POST "$DOCKER/build?t=$IMAGE&rm=1" -H "Content-Type: application/x-tar" \
    --data-binary @"$WORK/context.tar" > "$WORK/build.log"
if grep -q '"errorDetail"' "$WORK/build.log"; then
    echo "Build failed:" >&2; tail -n 20 "$WORK/build.log" >&2; exit 1
fi
built=$(api GET "$DOCKER/images/$IMAGE/json")
BUILT_ID=$(json 'd["Id"]' <<< "$built")
echo "    built"

if (( RESET )); then
    # Removing the stack also removes its containers, so a later 404 means already gone.
    failed=0
    while read -r kind id; do
        case "$kind" in
            stack) api DELETE "/api/stacks/$id?endpointId=$ENDPOINT_ID" >/dev/null || failed=1 ;;
            container) GONE_OK=1 api DELETE "$DOCKER/containers/$id?force=1&v=1" >/dev/null || failed=1 ;;
            image) GONE_OK=1 api DELETE "$DOCKER/images/$id?force=1" >/dev/null || failed=1 ;;
            volume) GONE_OK=1 api DELETE "$DOCKER/volumes/$id" >/dev/null || failed=1 ;;
        esac
    done < <(python3 - "$WORK/found.json" "$BUILT_ID" <<'PY'
import json, sys
f, built = json.load(open(sys.argv[1])), sys.argv[2]
for s in f["stacks"]: print("stack", s["id"])
for c in f["containers"]: print("container", c["id"])
for i in f["images"]:
    if i["id"] != built: print("image", i["id"])
for v in f["volumes"]: print("volume", v)
PY
)
    (( failed == 0 )) || { echo "Some deletions failed (see above); stopping." >&2; exit 1; }
    echo "    deleted"
    STACK_ID=""
fi

echo "5/6 Stack $STACK_NAME"
sed "s|^\(    image: \)ironbase-mcp:.*$|\1$IMAGE|" "$HERE/docker-compose.yml" > "$WORK/compose.yml"
if [[ -n "$STACK_ID" && -z "${IRONBASE_ADMIN_KEY:-}" ]]; then
    stack=$(api GET "/api/stacks/$STACK_ID")
    json 'd.get("Env") or []' <<< "$stack" > "$WORK/env.json"
else
    IRONBASE_ADMIN_KEY="$IRONBASE_ADMIN_KEY" python3 -c \
        'import json,os; print(json.dumps([{"name": "IRONBASE_ADMIN_KEY", "value": os.environ["IRONBASE_ADMIN_KEY"]}]))' \
        > "$WORK/env.json"
fi
python3 - "$WORK" "$STACK_NAME" "${STACK_ID:-}" > "$WORK/stack.json" <<'PY'
import json, sys, os
work, name, stack_id = sys.argv[1:4]
body = {"stackFileContent": open(os.path.join(work, "compose.yml")).read(),
        "env": json.load(open(os.path.join(work, "env.json")))}
if stack_id:
    body.update({"prune": False, "pullImage": False})
else:
    body["name"] = name
json.dump(body, sys.stdout)
PY
if [[ -n "$STACK_ID" ]]; then
    api PUT "/api/stacks/$STACK_ID?endpointId=$ENDPOINT_ID" -H "Content-Type: application/json" \
        --data-binary @"$WORK/stack.json" >/dev/null
    echo "    updated (data kept)"
else
    api POST "/api/stacks/create/standalone/string?endpointId=$ENDPOINT_ID" \
        -H "Content-Type: application/json" --data-binary @"$WORK/stack.json" >/dev/null
    echo "    created"
fi

echo "6/6 Health: $HEALTH_URL"
for _ in $(seq 1 60); do
    if curl -fs --connect-timeout 2 --max-time 3 -o /dev/null "$HEALTH_URL"; then
        echo "    up"
        exit 0
    fi
    sleep 2
done
echo "No healthy answer in 120 s; check the container log in Portainer." >&2
exit 1
