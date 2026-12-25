# Caddy dengan modul DNS RFC 2136 (DNS-01 untuk wildcard ke BIND tiruan).
FROM caddy:2-builder AS build
RUN xcaddy build --with github.com/caddy-dns/rfc2136

FROM caddy:2
COPY --from=build /usr/bin/caddy /usr/bin/caddy
