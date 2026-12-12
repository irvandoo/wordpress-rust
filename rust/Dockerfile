# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release -p web

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 cms
COPY --from=build /src/target/release/web /usr/local/bin/web
USER cms
WORKDIR /home/cms
ENV BIND_ADDR=0.0.0.0:3000 DATABASE_URL=sqlite://data/cms.db UPLOADS_DIR=data/uploads
VOLUME ["/home/cms/data"]
EXPOSE 3000
CMD ["web", "serve"]
