#!/bin/sh
# Starts the server now, and by itself whenever this computer starts.
# (Made by Subspace Eternal. Run it with: sh start.sh)
here=$(cd "$(dirname "$0")" && pwd -P) || exit 1
cd "$here" || exit 1
program=subspace-eternal-server
name=subspace-eternal-@TAG@
chmod 700 . && chmod +x "$program" || exit 1

# Waits until it says how it is; false: it doesn't run.
says() {
    n=0
    while [ ! -s status.txt ] && [ $n -lt 60 ]; do sleep 1; n=$((n + 1)); done
    if grep -q " runs on port " status.txt 2>/dev/null; then return 0; fi
    echo "It doesn't run yet. This is what it says:"
    ./"$program" --last
    return 1
}

# Ends what ran this folder under another name (another download was copied
# over it): two can't run in one folder.
others() {
    for f in /etc/systemd/system/subspace-eternal-*.service; do
        if [ "$f" != "/etc/systemd/system/$name.service" ] && grep -qxF "ExecStart=\"$path/$program\"" "$f" 2>/dev/null; then
            systemctl disable --now "$(basename "$f")" >/dev/null 2>&1
            rm -f "$f"
        fi
    done
}

if ! ./"$program" --version; then
    echo "This computer can't run the server. It needs Linux on an ordinary 64-bit processor (x86-64)."
    exit 1
fi

# The download for a pilot database: one question, once.
if [ -f new-database.txt ] && [ ! -f made.txt ]; then
    echo
    printf 'This makes a new PFRS here. What is it called? (Enter: PFRS) '
    read -r called || called=
    ./"$program" --new-database "${called:-PFRS}" || exit 1
    [ "$(id -u)" != 0 ] || chown -R "$(stat -c %u:%g "$program")" made.txt data
    echo
fi

# The download for a new directory: two questions, once.
if [ -f new-directory.txt ] && [ ! -f made.txt ]; then
    echo
    echo "This makes a new directory here. Two questions:"
    echo "Who knows its pilots? For a PFRS type db and its address, such as:"
    echo "  db 203.0.113.7:7701"
    echo "Without one, type the address of any directory of the network: this one backs it up."
    printf '(Only for trying things out: type TEST for a network of its own.) '
    while read -r other && [ -z "$other" ]; do printf 'db and its address, another address, or TEST: '; done
    [ -n "$other" ] || exit 1
    case "$other" in [Tt][Ee][Ss][Tt]) other= ;; esac
    printf 'What is it called, for players? (Enter: My directory) '
    read -r called || called=
    ./"$program" --new-directory "${called:-My directory}" "$other" || exit 1
    # (Whoever put the folder here runs it, not the administrator.)
    [ "$(id -u)" != 0 ] || chown -R "$(stat -c %u:%g "$program")" made.txt data
    echo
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
InaccessiblePaths=-/root/.ssh -/root/.bash_history -/etc/shadow -/etc/gshadow -/etc/ssh

[Install]
WantedBy=multi-user.target
END
    others
    systemctl daemon-reload
    systemctl enable "$name" >/dev/null 2>&1
    systemctl stop "$name" 2>/dev/null
    rm -f status.txt
    systemctl start "$name" || exit 1
    says || exit 1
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
sh "$here/stop.sh" quiet || exit 1
rm -f status.txt
nohup ./"$program" >/dev/null 2>&1 &
echo $! >server.pid
says || exit 1
case "$here" in
*[\'%]*) can=no ;;
*) can=yes ;;
esac
if [ $can = yes ] && command -v crontab >/dev/null 2>&1; then
    line="@reboot sh '$here/start.sh' # $name"
    { crontab -l 2>/dev/null | grep -v "# $name\$" | grep -vF "@reboot sh '$here/start.sh' #"; echo "$line"; } | crontab - &&
        echo "It starts by itself with this computer."
else
    echo "It can't start by itself with this computer: run start.sh again after a restart."
fi
echo "It runs. To stop it: sh stop.sh"
