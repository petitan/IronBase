# IronBase MCP server image built from a published GitHub release binary.
# Upgrade: set IRONBASE_VERSION and IRONBASE_SHA256 (sha256 of that release's
# mcp-ironbase-server-linux asset), then run deploy.sh again.
FROM ubuntu:24.04

ARG IRONBASE_VERSION=v1.0.702
ARG IRONBASE_SHA256=96bb2fe29ac13e0fc83f8e0d685939bd596294bbc7a7f3492869b503024b89d1

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && curl -fsSL -o /usr/local/bin/mcp-ironbase-server \
        "https://github.com/petitan/IronBase/releases/download/${IRONBASE_VERSION}/mcp-ironbase-server-linux" \
    && echo "${IRONBASE_SHA256}  /usr/local/bin/mcp-ironbase-server" | sha256sum -c - \
    && chmod 0755 /usr/local/bin/mcp-ironbase-server

WORKDIR /data
ENV MCP_HOST=0.0.0.0 \
    MCP_PORT=8080 \
    IRONBASE_PATH=/data/ironbase_data.mlite \
    MCP_CONFIG=/data/config.toml
EXPOSE 8080

# Graceful stop: the server flushes and marks a clean shutdown on SIGTERM
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/health || exit 1

ENTRYPOINT ["/usr/local/bin/mcp-ironbase-server"]
