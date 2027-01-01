#!/usr/bin/env python3
"""Appends the network bytes of each E,Losung container to netstats.jsonl; run by cron.

Counters add up from the container's start, so subtract consecutive rows to see traffic."""

import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

LOG = Path(__file__).resolve().parent / "logs" / "netstats.jsonl"


def docker(*args: str) -> str:
    return subprocess.run(["docker", *args], check=True, capture_output=True, text=True).stdout


ids = docker("ps", "-q", "--filter", "label=com.docker.compose.project=elosung").split()
now = datetime.now(timezone.utc).isoformat(timespec="seconds")
with LOG.open("a") as out:
    for container in json.loads(docker("inspect", *ids)) if ids else []:
        rx = tx = 0
        # Two header lines, then "eth0: <received bytes> 7 more fields <sent bytes> ...".
        for line in Path(f"/proc/{container['State']['Pid']}/net/dev").read_text().splitlines()[2:]:
            name, fields = line.split(":", 1)
            if name.strip() != "lo":
                rx += int(fields.split()[0])
                tx += int(fields.split()[8])
        row = {
            "ts": now,
            "container": container["Name"].lstrip("/"),
            "started": container["State"]["StartedAt"],
            "rx_bytes": rx,
            "tx_bytes": tx,
        }
        out.write(json.dumps(row) + "\n")
