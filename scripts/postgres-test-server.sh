#!/usr/bin/env bash
# Trvaru local PostgreSQL test server (development aid, loopback only).
#
# Provisions, starts, and stops a throwaway PostgreSQL cluster used by the
# TRVARU_TEST_POSTGRES_*-gated integration tests. Everything lives under
# target/ and uses synthetic credentials; nothing is installed system-wide.
#
# Usage:
#   scripts/postgres-test-server.sh bootstrap   # download+extract binaries (once)
#   scripts/postgres-test-server.sh init        # initdb cluster, TLS test CA, roles
#   scripts/postgres-test-server.sh start|stop|status|restart
#   scripts/postgres-test-server.sh env         # print the export lines
#
# After `init` (or `start`), connection URLs live in
# target/trvaru-test-tmp/postgres/test-env.sh — source it before cargo test.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PG_BINARIES="$ROOT/target/trvaru-pg/pgsql"
PGBIN="$PG_BINARIES/bin"
PGHOME="$ROOT/target/trvaru-test-tmp/postgres"
DATA="$PGHOME/data"
CERTS="$PGHOME/certs"
ENVFILE="$PGHOME/test-env.sh"
PORT="${TRVARU_TEST_POSTGRES_PORT:-55432}"
PG_VERSION_JAR_URL="https://repo1.maven.org/maven2/io/zonky/test/postgres/embedded-postgres-binaries-windows-amd64/17.12.0/embedded-postgres-binaries-windows-amd64-17.12.0.jar"
# SHA-256 published by Maven Central for the exact jar above
# (embedded-postgres-binaries-windows-amd64-17.12.0.jar.sha256).
PG_VERSION_JAR_SHA256="bebadbe868ed53adb1c12033a381e41005915205ea9fedaa2349f5467fa7016b"
SUPERUSER_PW="trvaru-test-local"
TEST_ROLE_PW="trvaru-test-pass"
LP_ROLE_PW="trvaru-lp-pass"
NOPRIV_ROLE_PW="trvaru-nopriv-pass"

winpath() { cygpath -w "$1" | tr '\\' '/'; }
ospath() { cygpath -w "$1"; }

bootstrap() {
    if [ -x "$PGBIN/postgres.exe" ]; then
        echo "binaries already present at $PG_BINARIES"
        return
    fi
    mkdir -p "$ROOT/target/trvaru-pg/dl" "$PG_BINARIES"
    local jar="$ROOT/target/trvaru-pg/dl/pgbin.jar"
    curl -fsSL -o "$jar" "$PG_VERSION_JAR_URL"
    local actual
    actual=$(sha256sum "$jar" | awk '{print $1}')
    if [ "$actual" != "$PG_VERSION_JAR_SHA256" ]; then
        echo "checksum mismatch for $jar: got $actual, expected $PG_VERSION_JAR_SHA256" >&2
        rm -f "$jar"
        return 1
    fi
    unzip -o -q "$jar" -d "$ROOT/target/trvaru-pg/dl"
    tar -xf "$ROOT/target/trvaru-pg/dl/postgres-windows-x86_64.txz" -C "$PG_BINARIES"
    "$PGBIN/postgres.exe" --version
}

init() {
    bootstrap
    if [ -f "$DATA/PG_VERSION" ]; then
        echo "cluster already initialized at $DATA"
    else
        mkdir -p "$CERTS"
        printf '%s' "$SUPERUSER_PW" > "$PGHOME/pw.txt"
        "$PGBIN/initdb.exe" -D "$(ospath "$DATA")" -U postgres \
            -A scram-sha-256 --pwfile="$(ospath "$PGHOME/pw.txt")" \
            -E UTF8 --locale=C --no-instructions
        # Test CA + loopback server certificate (openssl CLI, never trusted
        # by anything outside this throwaway cluster).
        MSYS_NO_PATHCONV=1 openssl req -x509 -newkey rsa:2048 -nodes \
            -keyout "$CERTS/ca.key" -out "$CERTS/ca.crt" -days 3650 \
            -subj "/CN=Trvaru Test CA" \
            -addext "basicConstraints=critical,CA:TRUE" \
            -addext "keyUsage=critical,keyCertSign,cRLSign" >/dev/null 2>&1
        MSYS_NO_PATHCONV=1 openssl req -newkey rsa:2048 -nodes \
            -keyout "$CERTS/server.key" -out "$CERTS/server.csr" \
            -subj "/CN=localhost" >/dev/null 2>&1
        printf 'subjectAltName=DNS:localhost,IP:127.0.0.1\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n' \
            > "$CERTS/server.ext"
        openssl x509 -req -in "$CERTS/server.csr" -CA "$CERTS/ca.crt" \
            -CAkey "$CERTS/ca.key" -CAcreateserial -out "$CERTS/server.crt" \
            -days 3650 -extfile "$CERTS/server.ext" >/dev/null 2>&1
        cat >> "$DATA/postgresql.conf" <<EOF
listen_addresses = '127.0.0.1,127.0.0.2'
port = $PORT
ssl = on
ssl_cert_file = '$(winpath "$CERTS/server.crt")'
ssl_key_file = '$(winpath "$CERTS/server.key")'
log_min_messages = warning
EOF
    fi
    start
    # Roles/databases via single-user mode would require a stop; use a driver
    # round-trip through psql when present, otherwise single-user fallback.
    if [ -x "$PGBIN/psql.exe" ]; then
        PGPASSWORD="$SUPERUSER_PW" "$PGBIN/psql.exe" -h 127.0.0.1 -p "$PORT" \
            -U postgres -d postgres -c \
            "CREATE ROLE trvaru_test LOGIN PASSWORD '$TEST_ROLE_PW';
             CREATE DATABASE trvaru_test OWNER trvaru_test;
             CREATE ROLE trvaru_lp LOGIN PASSWORD '$LP_ROLE_PW';
             CREATE ROLE trvaru_nopriv LOGIN PASSWORD '$NOPRIV_ROLE_PW';
             CREATE DATABASE trvaru_second OWNER trvaru_test;" || true
    else
        stop
        printf "CREATE ROLE trvaru_test LOGIN PASSWORD '$TEST_ROLE_PW';\nCREATE DATABASE trvaru_test OWNER trvaru_test;\nCREATE ROLE trvaru_lp LOGIN PASSWORD '$LP_ROLE_PW';\nCREATE ROLE trvaru_nopriv LOGIN PASSWORD '$NOPRIV_ROLE_PW';\nCREATE DATABASE trvaru_second OWNER trvaru_test;\n" \
            | "$PGBIN/postgres.exe" --single -D "$(ospath "$DATA")" -E postgres >/dev/null 2>&1 || true
        start
    fi
    write_env
}

start() {
    if [ -f "$DATA/postmaster.pid" ]; then
        echo "server already running"
    else
        "$PGBIN/pg_ctl.exe" -D "$(ospath "$DATA")" \
            -l "$(ospath "$PGHOME/server.log")" -w -t 30 start
    fi
    write_env
}

stop() {
    if [ -f "$DATA/postmaster.pid" ]; then
        "$PGBIN/pg_ctl.exe" -D "$(ospath "$DATA")" -w -m fast stop
    else
        echo "server not running"
    fi
}

status() {
    "$PGBIN/pg_ctl.exe" -D "$(ospath "$DATA")" status || true
}

write_env() {
    local ca
    ca="$(winpath "$CERTS/ca.crt" | sed 's/:/%3A/')"
    cat > "$ENVFILE" <<EOF
# Trvaru local PostgreSQL test server (loopback only, synthetic credentials).
export TRVARU_TEST_POSTGRES_URL="postgresql://trvaru_test:$TEST_ROLE_PW@127.0.0.1:$PORT/trvaru_test?sslmode=disable"
export TRVARU_TEST_POSTGRES_TLS_URL="postgresql://trvaru_test:$TEST_ROLE_PW@localhost:$PORT/trvaru_test?sslmode=verify-full&sslrootcert=$ca"
export TRVARU_TEST_POSTGRES_ADMIN_URL="postgresql://postgres:$SUPERUSER_PW@127.0.0.1:$PORT/postgres?sslmode=disable"
export TRVARU_TEST_POSTGRES_LP_URL="postgresql://trvaru_lp:$LP_ROLE_PW@127.0.0.1:$PORT/trvaru_test?sslmode=disable"
export TRVARU_TEST_POSTGRES_NOPRIV_URL="postgresql://trvaru_nopriv:$NOPRIV_ROLE_PW@127.0.0.1:$PORT/trvaru_test?sslmode=disable"
EOF
    echo "wrote $ENVFILE"
}

env() {
    if [ -f "$ENVFILE" ]; then cat "$ENVFILE"; else echo "run init first"; exit 1; fi
}

case "${1:-}" in
    bootstrap) bootstrap ;;
    init) init ;;
    start) start ;;
    stop) stop ;;
    restart) stop; start ;;
    status) status ;;
    env) env ;;
    *) echo "usage: $0 {bootstrap|init|start|stop|restart|status|env}" >&2; exit 2 ;;
esac
