"""What the bar notices by itself: the Claude plan, who listens or watches, drives that come and go, and tired eyes."""
from datetime import datetime
import http.client
import json
import os
from pathlib import Path
import shutil
import subprocess
import threading
import time
import urllib.error
import urllib.request

import awmlib as dl

USAGE = 'https://api.anthropic.com/api/oauth/usage'
EVERY, LONGEST = 300, 21600
NAMES = {'session': 'Session', 'weekly_all': 'Week'}


def claude_login():
    return Path(os.environ.get('CLAUDE_CONFIG_DIR') or Path.home() / '.claude') / '.credentials.json'


def claude_file():
    return dl.awm_state() / 'claude.json'


def moment(text):
    try:
        return datetime.fromisoformat(text).timestamp()
    except (TypeError, ValueError):
        return 0


def limits(payload):
    """[(name, percent, when it starts over)], the session first."""
    found = []
    for one in payload.get('limits') or []:
        if isinstance(one, dict) and isinstance(one.get('percent'), (int, float)):
            scope = one.get('scope') if isinstance(one.get('scope'), dict) else {}
            model = scope.get('model') if isinstance(scope.get('model'), dict) else {}
            name = NAMES.get(one.get('kind')) or str(model.get('display_name') or one.get('kind') or '?')
            found.append([name, float(one['percent']), moment(one.get('resets_at'))])
    if not found:
        for key, name in (('five_hour', 'Session'), ('seven_day', 'Week')):
            one = payload.get(key)
            if isinstance(one, dict) and isinstance(one.get('utilization'), (int, float)):
                found.append([name, float(one['utilization']), moment(one.get('resets_at'))])
    return found


def claude_known(now=None):
    """The last answer. A limit that has started over since then counts from zero."""
    now = now or time.time()
    kept = dl.read_json(claude_file(), {}) or {}
    if not isinstance(kept, dict):
        return {}
    rows = [row for row in kept.get('limits') or [] if isinstance(row, list) and len(row) == 3]
    return kept | {'limits': [[name, 0. if 0 < again < now else used, 0 if again < now else again] for name, used, again in rows]}


def claude_ask(now=None, fetch=None):
    """One question to Anthropic with the login Claude Code keeps. It is only read: renewing it could log Claude out."""
    now = now or time.time()
    kept = dl.read_json(claude_file(), {})
    kept = kept if isinstance(kept, dict) else {}
    wait = kept.get('wait')
    if isinstance(wait, (int, float)) and now < wait <= now + LONGEST + 5:
        return
    kept['wait'] = now + EVERY - 10
    try:
        login = json.loads(claude_login().read_text())['claudeAiOauth']
        if login.get('expiresAt', 0) / 1000 < now:
            kept['problem'] = 'login'
        else:
            payload = (fetch or claude_fetch)(login['accessToken'])
            kept.update(limits=limits(payload), time=now, problem=None)
    except urllib.error.HTTPError as exc:
        kept['problem'] = 'login' if exc.code in (401, 403) else 'busy'
        later = exc.headers.get('retry-after', '') if exc.headers else ''
        if later.isdecimal():
            kept['wait'] = now + max(EVERY, min(LONGEST, int(later[:9]) + 5))
    except (OSError, http.client.HTTPException, ValueError, KeyError, TypeError, AttributeError):
        kept['problem'] = 'offline' if claude_login().is_file() else 'login'
    dl.write_json(claude_file(), kept)


class Stay(urllib.request.HTTPRedirectHandler):
    """The login goes to Anthropic and nowhere else, whatever the answer says."""
    def redirect_request(self, *_):
        return None


def claude_fetch(token, url=USAGE):
    ask = urllib.request.Request(url, headers={'Authorization': 'Bearer ' + token, 'Accept': 'application/json',
                                                 'anthropic-beta': 'oauth-2025-04-20', 'User-Agent': 'claude-code/2.1.0'})
    with urllib.request.build_opener(Stay).open(ask, timeout=15) as reply:
        return json.loads(reply.read(1 << 20))


def listeners(run=None):
    """The names of the programs that record from a real microphone.

    A stream that has just started may not have a source yet, so what it says about itself counts too.
    """
    def ask(what):
        got = subprocess.run(['pactl', '-f', 'json', 'list', what], env=dict(os.environ, LC_ALL='C'), capture_output=True, text=True, timeout=4)
        return json.loads(got.stdout or '[]')
    ask = run or ask
    try:
        streams = ask('source-outputs')
        if not streams:
            return []
        inner = {s.get('index') for s in ask('sources') if str(s.get('name', '')).endswith('.monitor')}
        names = []
        for s in streams:
            about = s.get('properties') or {}
            if s.get('corked') or s.get('source') in inner or 'true' in (about.get('stream.monitor'), about.get('stream.capture.sink')) or \
                    'pavucontrol' in str(about.get('application.id', '')).lower() or about.get('media.name') == 'Peak detect':
                continue
            names.append(about.get('application.name') or about.get('application.process.binary') or about.get('node.name') or '')
        return sorted(set(names))
    except (OSError, ValueError, TypeError, AttributeError, subprocess.SubprocessError):
        return []


def watchers(devices=Path('/sys/class/video4linux'), proc=Path('/proc')):
    """The names of the programs that have a camera open. The driver counts them, so nothing is searched while it is off."""
    busy = False
    for device in devices.glob('video*'):
        try:
            busy |= int((device / 'device/driver/module/refcnt').read_text()) > 0
        except (OSError, ValueError):
            pass
    if not busy:
        return []
    names = set()
    for folder in proc.glob('[0-9]*'):
        try:
            if any(os.readlink(fd).startswith('/dev/video') for fd in (folder / 'fd').iterdir()):
                name = (folder / 'comm').read_text().strip()
                names.add('' if name in ('pipewire', 'wireplumber') else name)
        except OSError:
            pass
    return sorted(names)


def end(process):
    """Stop a helper and collect it, so no zombie is left when the bar starts itself again."""
    if process and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=1)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


class Eyes:
    """Every so many minutes at the PC, a word to look away. Time without mouse and keys counts as a rest."""
    REST = 180

    def __init__(self, tired):
        self.tired, self.every, self.process = tired, 0, None
        self.since, self.away = time.monotonic(), False

    def follow(self, every):
        if every == self.every:
            return
        self.every, self.since, self.away = every, time.monotonic(), False
        end(self.process)
        self.process = None
        if every and shutil.which('swayidle'):
            self.process = subprocess.Popen(['swayidle', '-C', '/dev/null', '-w', 'timeout', str(self.REST), 'echo away', 'resume', 'echo back'],
                                            text=True, bufsize=1,
                                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            threading.Thread(target=self.listen, args=(self.process,), daemon=True).start()

    def listen(self, process):
        for line in process.stdout:
            self.away, self.since = line.strip() == 'away', time.monotonic()

    def look(self, now=None):
        """Called now and then. A PC that slept in between has rested."""
        now = now or time.monotonic()
        if self.every and not self.away and now - self.since >= self.every * 60:
            self.since = now
            self.tired()

    def stop(self):
        self.follow(0)
