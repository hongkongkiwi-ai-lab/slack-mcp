FROM rust:1.88-slim AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY tests ./tests
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 mcp \
    && useradd --system --uid 10001 --gid 10001 --create-home mcp

COPY --from=builder /app/target/release/slack-mcp /usr/local/bin/slack-mcp

USER 10001:10001
ENV MCP_TRANSPORT=http \
    MCP_HTTP_BIND_HOST=0.0.0.0 \
    MCP_HTTP_PORT=3000 \
    SLACK_MCP_ADD_MESSAGE_TOOL=false

EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/slack-mcp"]
