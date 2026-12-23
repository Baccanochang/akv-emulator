# Modified by AKV Studio to build the Rust service and web UI.
FROM node:24-bookworm-slim AS frontend
WORKDIR /src/rust/web
COPY rust/web/package*.json ./
RUN npm ci
COPY rust/web/ ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY rust/vault rust/vault
COPY rust/desktop rust/desktop
COPY --from=frontend /src/rust/web/dist rust/web/dist
RUN cargo build -p akv-server --locked --release --features web-ui

FROM debian:bookworm-slim
COPY LICENSE NOTICE.md /usr/share/doc/akv-studio/
RUN mkdir /data && chown 10001:10001 /data
COPY --from=build /src/target/release/akv-server /usr/local/bin/
USER 10001:10001
ENV AKV_DATA_DIR=/data
EXPOSE 4997
ENTRYPOINT ["/usr/local/bin/akv-server","--container"]
CMD ["--web-ui"]
