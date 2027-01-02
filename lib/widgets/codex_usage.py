import http.client
import json
import os
from pathlib import Path
import time
import urllib.error
import urllib.request

import awmlib as dl

URL = 'https://chatgpt.com/backend-api/wham/usage'
EVERY = 300
MESSAGES = {'login': 'Sign in to OpenAI Codex in Hermes', 'offline': 'OpenAI cannot be reached now',
            'busy': 'OpenAI asks to wait before the next look', 'empty': 'No Codex limits reported'}


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


def token():
    root = Path(os.environ.get('HERMES_HOME') or Path.home() / '.hermes')
    auth = dl.read_json(root / 'auth.json', {})
    pool = auth.get('credential_pool', {}).get('openai-codex') or []
    for entry in sorted(pool, key=lambda e: e.get('priority', 0)):
        if entry.get('auth_type') == 'oauth' and entry.get('access_token') and entry.get('base_url') in (
                None, '', 'https://chatgpt.com/backend-api/codex', 'https://chatgpt.com/backend-api'):
            return entry['access_token']
    return auth.get('providers', {}).get('openai-codex', {}).get('tokens', {}).get('access_token')


def fetch(access):
    req = urllib.request.Request(URL, headers={'Authorization': 'Bearer ' + access,
                                 'User-Agent': 'codex-cli', 'Accept': 'application/json'})
    with urllib.request.build_opener(NoRedirect).open(req, timeout=12) as response:
        return json.loads(response.read(1 << 20))


def limits(payload, now):
    rate = payload.get('rate_limit') or {}
    result = []
    for key, fallback in (('primary_window', 'Session'), ('secondary_window', 'Week')):
        window = rate.get(key)
        if not isinstance(window, dict):
            continue
        used = window.get('used_percent')
        if type(used) not in (int, float) or not 0 <= used <= 100:
            continue
        span = window.get('limit_window_seconds')
        name = 'Week' if span == 604800 else 'Session' if span == 18000 else fallback
        reset = window.get('reset_at')
        if not reset and type(window.get('reset_after_seconds')) in (int, float):
            reset = now + window['reset_after_seconds']
        if type(reset) not in (int, float) or not 0 < reset < 1e11:
            reset = 0
        result.append([name, used, reset])
    return sorted(result, key=lambda row: row[0] != 'Session')


def cache():
    return dl.awm_state() / 'codex-limits.json'


def known(now=None):
    now = now or time.time()
    data = dl.read_json(cache(), {})
    if not isinstance(data, dict) or not isinstance(data.get('limits', []), list):
        return {}
    rows = []
    for row in data.get('limits', []):
        if not isinstance(row, list) or len(row) != 3:
            continue
        name, used, reset = row
        if name in ('Week', 'Session') and type(used) in (int, float) and 0 <= used <= 100 and type(reset) in (int, float) and 0 <= reset < 1e11:
            rows.append([name, 0, 0] if 0 < reset <= now else row)
    data['limits'] = rows
    return data


def ask():
    now = time.time()
    old = known(now)
    wait = old.get('wait')
    if type(wait) in (int, float) and now < wait <= now + 21600:
        return old
    answer = {'wait': now + EVERY - 5}
    try:
        access = token()
        if not access:
            answer['problem'] = 'login'
        else:
            rows = limits(fetch(access), now)
            if rows:
                answer.update(limits=rows, time=now)
                for _, _, reset in rows:
                    if reset > now:
                        answer['wait'] = min(answer['wait'], reset)
            else:
                answer['problem'] = 'empty'
    except urllib.error.HTTPError as exc:
        answer['problem'] = 'login' if exc.code in (401, 403) else 'busy' if exc.code == 429 else 'offline'
        later = exc.headers.get('Retry-After', '') if exc.headers else ''
        if later.isdecimal():
            answer['wait'] = now + max(EVERY, min(21600, int(later[:8]) + 5))
    except (OSError, http.client.HTTPException, ValueError, TypeError, AttributeError, KeyError, OverflowError):
        answer['problem'] = 'offline'
    dl.write_json(cache(), answer)
    return answer


def describe(rows, translate):
    now = time.time()
    for name, used, reset in rows:
        text = f'{translate(name)} {used:.0f}%'
        if reset > now:
            when = time.localtime(reset)
            day = '' if when[:3] == time.localtime(now)[:3] else f'{when.tm_mday}/{when.tm_mon} '
            text += f' · {translate("starts over")} {day}{dl.clock_text(when)}'
        yield text


def on_ring(plans, choice='auto'):
    """Which plan the ring shows, how much of it is used and whether that is nearly all: (name, percent, warn).
    Automatic takes the fuller session, but a plan that reached a limit makes way for one that still has room."""
    names = {'claude': 'Claude', 'openai': 'OpenAI · Codex'}
    if names.get(choice) in plans:
        plans = {names[choice]: plans[names[choice]]}
    found = []
    for name, rows in plans.items():
        if rows:
            most = max(used for _, used, _ in rows)
            session = next((used for window, used, _ in rows if window == 'Session'), most)
            found.append((most < 100, 100 if most >= 100 else session, name, most >= 90))
    if not found:
        return None, None, False
    _, used, name, warn = max(found, key=lambda plan: plan[:2])
    return name, used, warn


CLAUDE_MESSAGES = {'login': 'Open Claude Code once to refresh the login', 'offline': 'Claude cannot be reached now',
                   'busy': 'Claude asks to wait before the next look'}


def message(name, data):
    if name == 'Claude':
        return CLAUDE_MESSAGES.get(data.get('problem'), 'Asking Claude')
    return MESSAGES.get(data.get('problem'), 'Asking OpenAI')
