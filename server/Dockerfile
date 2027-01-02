# Build it from the top folder: docker build -f server/Dockerfile -t ultra-reader-server .
FROM rust:1-slim AS build
WORKDIR /src
COPY crates/ultra-ontology crates/ultra-ontology
COPY server server
RUN cargo build --release --locked --manifest-path server/Cargo.toml

FROM debian:stable-slim
RUN useradd --system --uid 10001 reader && mkdir /data && chown reader /data
COPY --from=build /src/server/target/release/ultra-reader-server /usr/local/bin/
USER reader
ENV ULTRA_LISTEN=0.0.0.0:8787 ULTRA_DATA=/data
VOLUME /data
EXPOSE 8787
CMD ["ultra-reader-server"]
