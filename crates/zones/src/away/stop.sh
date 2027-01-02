#!/bin/sh
# Stops the server; it doesn't start by itself any more either.
here=$(cd "$(dirname "$0")" && pwd -P) || exit 1
cd "$here" || exit 1
program=subspace-eternal-server
path=$(printf %s "$here" | sed 's/%/%%/g')
# (Also what runs this folder under another name: another download was copied
# over it.)
for f in /etc/systemd/system/subspace-eternal-*.service; do
    grep -qxF "ExecStart=\"$path/$program\"" "$f" 2>/dev/null || continue
    name=$(basename "$f" .service)
    if [ "$(id -u)" != 0 ]; then
        exec sudo sh "$here/stop.sh"
    fi
    systemctl disable --now "$name" >/dev/null 2>&1
    rm -f "/etc/systemd/system/$name.service"
    systemctl daemon-reload
done
name=subspace-eternal-@TAG@
if command -v crontab >/dev/null 2>&1 && crontab -l 2>/dev/null | grep -q "# $name\$"; then
    crontab -l | grep -v "# $name\$" | crontab -
fi
if [ -f server.pid ]; then
    pid=$(cat server.pid)
    # (Another program may have that number by now.)
    case "$(readlink "/proc/$pid/exe" 2>/dev/null)" in
    "$here/subspace-eternal-server"*)
        echo stop >stop.txt
        kill "$pid" 2>/dev/null
        n=0
        while kill -0 "$pid" 2>/dev/null && [ $n -lt 60 ]; do sleep 1; n=$((n + 1)); done
        rm -f stop.txt
        if kill -0 "$pid" 2>/dev/null; then
            echo "It doesn't stop. Try again in a minute."
            exit 1
        fi
        ;;
    esac
    rm -f server.pid
fi
[ "$1" = quiet ] || echo "It is stopped. To start it again: sh start.sh"
