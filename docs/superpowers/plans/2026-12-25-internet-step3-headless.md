# Internet play, step 3: the server version, controlled from the PC

**Goal:** Zone Host makes a folder that runs a zone on a rented (or any other) computer without a
screen; Zone Host on the owner's PC controls it, sends it new beacons and brings it home again.
Directory Host makes the same kind of folder for a directory.

**Spec:** `2026-12-25-internet-play-design.md` ("The VPS", "Headless folder"), approved.
Carried out in the session itself, one independent review at the end, as steps 1, 2a and 2b.

## Decisions

- **One server program for both**, `subspace-eternal-server` (crate `headless`; no macroquad). It
  runs what its folder holds. Linux: static musl; Windows: ordinary `.exe`. Both lie in
  `server files/` next to Zone Host.
- **The folder** `<zone>-server-linux` / `-windows`: the program, `START HERE.txt`, `start.sh`,
  `stop.sh` (or `start.cmd`, `stop.cmd`), `made.txt` (what it is, a new number each time it is made,
  the owner's public key), `from home/<that number>/` (beacon, settings, the zone's key, records).
  Never the owner's own key.
- **Taken in once**: at its start the program moves `from home/<n>` to `data/`. If `data/` has that
  zone already, only the beacon is replaced: records, settings and key there stay, whatever is
  uploaded. Exception: the zone went home since; then what comes from home counts, and the old
  data is kept aside.
- **A zone in one place**: making the folder shuts the zone at home down (after asking) and marks it
  "away" (`away.txt`: address, when). Starting it at home anyway asks first. The directory warns too.
- **Controls** as at home (protocol 15), and: name, description and most players (from the next start;
  the port only at home), restart, new beacon (same zone only), bring home. The zone's certificate is known from the
  folder, so nobody else can pass for the server.
- **Bring home**: the zone shuts down, then the program serves only the owner, who fetches one
  archive and checks it. Only when he has said "got it" does the server mark its copy "went home" and
  never runs it again. If he isn't heard for ten minutes, the zone starts again there.
- **After shut-down from afar** it stays off until the server computer restarts or somebody runs
  `start.sh`. Said before.
- **Survives a restart**: systemd (Linux), a scheduled task (Windows), both made by the start script.
- **Directory**: folder only. Its settings are changed on the PC and the folder is uploaded again;
  its pilots on the server are never replaced. No remote window for it yet (leftovers).

## Tasks

1. `net::control`: files by pieces both ways, `Restart`, `GoHome`, `Settings`; protocol 15.
2. `server::control`: the desk's side, behind a trait `Grounds`; `End` says why a zone ended.
3. `zones::away`: making, taking in, the marker; `zones::home`: archive and handing over.
4. crate `headless`: the program. Tests: whole life of a folder over the real network.
5. Zone Host: make a server version, connect, everything above.
6. Directory Host: make a server version.
7. CI: both server files in both packages; the folder really installed, killed and stopped on both
   systems; Linux file run in old and tiny containers.
8. Guides, docs, real programs together, independent review.

## Review focus

- A folder uploaded over a running or older one, half uploaded, or in the wrong place.
- The connection lost at every moment of bringing home and of sending a beacon: no lost records, no
  zone in two places without being told.
- Paths and names from an archive or a beacon; somebody else's zone, another owner's key.
- Folder names with spaces; no systemd; no administrator; port taken.
- Secrets in logs, in the folder, in messages.
