#!/bin/sh
# Starts the server now, and by itself whenever this computer starts.
# (Made by Subspace Eternal. Run it with: sh start.sh)
here=$(cd "$(dirname "$0")" && pwd) || exit 1
cd "$here" || exit 1
program=subspace-eternal-server
name=subspace-eternal-@TAG@
chmod +x "$program" || exit 1

if ! ./"$program" --version; then
    echo "This computer can't run the server. It needs Linux on an ordinary 64-bit processor (x86-64)."
    exit 1
fi

if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    if [ "$(id -u)" != 0 ]; then
        if command -v sudo >/dev/null 2>&1; then
            echo "This needs the administrator (sudo may ask for your password)."
            exec sudo sh "$here/start.sh"
        fi
        echo "Run this as the administrator (root)."
        exit 1
    fi
    # It runs as whoever put the folder here, and can write nowhere else.
    user=$(stat -c %U "$here/$program")
    path=$(printf %s "$here" | sed 's/%/%%/g')
    cat >"/etc/systemd/system/$name.service" <<END
[Unit]
Description=Subspace Eternal server ($name)
After=network-online.target
Wants=network-online.target
StartLimitIntervalSec=0

[Service]
User=$user
WorkingDirectory=$path
ExecStart="$path/$program"
Restart=on-failure
RestartSec=5
TimeoutStopSec=60
NoNewPrivileges=yes
CapabilityBoundingSet=
ProtectSystem=strict
ReadWritePaths="$path"
PrivateTmp=yes

[Install]
WantedBy=multi-user.target
END
    systemctl daemon-reload
    systemctl enable "$name" >/dev/null 2>&1
    systemctl restart "$name" || exit 1
    sleep 3
    if ! systemctl is-active --quiet "$name"; then
        echo "It doesn't run. This is what it said last:"
        ./"$program" --last
        exit 1
    fi
    port=$(./"$program" --port)
    if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
        ufw allow "$port/udp" >/dev/null && echo "Opened port $port in this computer's firewall (ufw)."
    elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
        firewall-cmd --quiet --permanent --add-port="$port/udp" && firewall-cmd --quiet --reload &&
            echo "Opened port $port in this computer's firewall (firewalld)."
    fi
    echo "It runs, and starts by itself with this computer. To stop it: sh stop.sh"
    exit 0
fi

# Without systemd: in the background, and again from cron.
sh "$here/stop.sh" >/dev/null 2>&1
nohup ./"$program" >/dev/null 2>&1 &
echo $! >server.pid
if command -v crontab >/dev/null 2>&1; then
    line="@reboot sh '$here/start.sh' # $name"
    { crontab -l 2>/dev/null | grep -v "# $name\$"; echo "$line"; } | crontab - &&
        echo "It starts by itself with this computer."
else
    echo "This computer has no way to start it by itself: run start.sh again after a restart."
fi
sleep 3
if ! kill -0 "$(cat server.pid)" 2>/dev/null; then
    echo "It doesn't run. This is what it said last:"
    ./"$program" --last
    exit 1
fi
echo "It runs. To stop it: sh stop.sh"
