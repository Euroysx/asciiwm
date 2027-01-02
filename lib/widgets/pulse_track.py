"""Event-driven MPRIS clock and optional, session-only lyrics for Pulse.

Use Tracker on the GTK main thread. Only start() needs PyGObject. A positive
correction advances the lyrics, never the displayed playback position.
"""
from bisect import bisect_right
from dataclasses import dataclass
from email.utils import parsedate_to_datetime
from hashlib import sha256
from html import unescape
from http.client import HTTPException
import json
import math
import os
from pathlib import Path
import queue
import random
import re
import stat
from statistics import median
import subprocess as sp
import threading
import time
import unicodedata
from urllib.error import HTTPError
from urllib.parse import quote, unquote, urlencode, urlsplit
from urllib.request import Request, urlopen

LIMIT = 512 * 1024
STAMP = re.compile(r'\[(\d{1,4}):([0-5]?\d)(?:[.:](\d{1,3}))?\]')
WORD = re.compile(r'<(\d{1,4}):([0-5]?\d)(?:[.:](\d{1,3}))?>')
EXTRA = re.compile(r'\b(?:feat|ft|featuring|with|remaster(?:ed)?|official|lyrics?|explicit|hd|4k)\b', re.I)
MUSIC = '♪'
YRC_LINE = re.compile(r'\[(\d{1,8}),(\d{1,8})\](?=\()')
YRC_WORD = re.compile(r'\((\d{1,8}),(\d{1,8}),-?\d+\)')
CREDIT = re.compile(r'(?:[\w ,&/]{0,40}\bby|[\u4e00-\u9fff/ ]{0,8}(?:词|詞|曲|制作|製作|制作人|製作人|监制|監製|混音|母带|母帶|录音|錄音|吉他|贝斯|貝斯|鼓|和声|和聲|和音|出品|发行|發行|演唱|原唱|策划|统筹|企划|工程师|键盘|弦乐)|OP|SP|ISRC|(?:lyricist|composer|arranger|producer)s?)'
                    r'\s*(?:：|\s:|:\s)\s*\S', re.I)
SILENT = re.compile('纯音乐|純音樂|没有填词|沒有填詞|暂无歌词')
LEAD, SHORT_GAP = 100, 3000
OFFSET = re.compile(r'\[offset:\s*([+-]?\d{1,8})\]', re.I)


@dataclass(frozen=True)
class Lyrics:
    times: tuple = ()  # integer milliseconds
    lines: tuple = ()
    plain: str = ''
    words: tuple = ()

    def scene(self, position, offset=0):
        if position is None or not self.times:
            return None
        now = position * 1000 + offset
        i = bisect_right(self.times, now + LEAD) - 1
        if i < 0:
            return None
        end = self.times[i+1] if i + 1 < len(self.times) else None
        if not self.lines[i] and i and self.lines[i-1] and end is not None and end - self.times[i] < SHORT_GAP:
            i -= 1
        following = next((line for line in self.lines[i+1:] if line), '')
        if not self.lines[i] and not following:
            return None
        return dict(line=self.lines[i] or MUSIC, next=following, start=self.times[i], end=end,
                    words=self.words[i] if self.words else ())

    def at(self, position, offset=0):
        if position is None:
            return '', '', ''
        i = bisect_right(self.times, position * 1000 + offset) - 1
        return tuple(self.lines[j] if 0 <= j < len(self.lines) else '' for j in (i-1, i, i+1))


EMPTY = Lyrics()


def sung(words, now):
    """How many characters are sung by now, with a fraction inside the current word."""
    i = bisect_right(words, now, key=lambda word: word[0]) - 1
    if i < 0:
        return 0.
    start, first = words[i]
    if i + 1 == len(words):
        return float(first)
    end, last = words[i+1]
    return first + (last - first) * min(1., (now - start) / max(1, min(end - start, 900)))


def milliseconds(stamp):
    return (int(stamp[1])*60 + int(stamp[2]))*1000 + int((stamp[3] or '').ljust(3, '0'))


def word_cues(line):
    found = list(WORD.finditer(line))
    if not found:
        return line, ()
    out, cues = line[:found[0].start()].lstrip(), []
    for n, stamp in enumerate(found):
        cues.append((milliseconds(stamp), len(out)))
        piece = line[stamp.end():found[n+1].start() if n + 1 < len(found) else len(line)]
        out += piece.lstrip() if not out or out.endswith(' ') else piece
    out = out.rstrip()
    cues = [(ms, min(at, len(out))) for ms, at in cues]
    if cues[-1][1] < len(out):
        cues.append((cues[-1][0] + 500, len(out)))
    return out, tuple(cues)


def scalar(value):
    value = value.strip()
    if value[:1] == "'" and value[-1:] == "'" and len(value) > 1:
        return value[1:-1].replace("''", "'")
    if value[:1] == '"':
        try:
            return json.loads(value)
        except ValueError:
            return ''
    return value


def parse_words(text):
    """The word timing in LRCLIB's lyricsfile. Only its own fixed layout, not YAML in general."""
    rows, inside, word = [], False, None
    for raw in text[:LIMIT].replace('\0', '').splitlines():
        if not raw.startswith((' ', '-')):
            inside = raw.rstrip() == 'lines:'
            continue
        if not inside:
            continue
        key, _, value = raw.strip().removeprefix('- ').partition(':')
        if raw.startswith('- '):
            rows.append(dict(words=[]))
            word = None
        if not rows:
            continue
        if raw.startswith('  - text:'):
            word = [None, scalar(value)]
            rows[-1]['words'].append(word)
        elif key in ('start_ms', 'end_ms') and value.strip().isdigit():
            if raw.startswith('    '):
                if word and key == 'start_ms':
                    word[0] = int(value)
            else:
                rows[-1][key] = int(value)
    timed = []
    for row in rows:
        start, found = row.get('start_ms'), row['words']
        if start is None or not found or any(ms is None for ms, _ in found):
            return EMPTY
        timed.append((start, row.get('end_ms', 0), found))
    return by_word(timed)


def by_word(rows):
    times, lines, words = [], [], []
    for n, (start, end, found) in enumerate(rows):
        line, cues = '', []
        for ms, part in found:
            cues.append((max(ms, cues[-1][0] if cues else 0), len(line)))
            line += part
        end = max(end, cues[-1][0] + 200)
        line = line.rstrip()
        cues = [(ms, min(at, len(line))) for ms, at in cues] + [(end, len(line))]
        if times and start < times[-1]:
            return EMPTY
        times.append(start)
        lines.append(line)
        words.append(tuple(cues))
        after = rows[n+1][0] if n + 1 < len(rows) else None
        if after is None or after - end > 5000:
            times.append(end + 1200)
            lines.append('')
            words.append(())
    return Lyrics(tuple(times), tuple(lines), words=tuple(words))


def parse_yrc(text):
    rows = []
    for raw in text[:LIMIT].replace('\0', '').splitlines():
        head = YRC_LINE.match(raw)
        if not head:
            continue
        found = list(YRC_WORD.finditer(raw, head.end()))
        ends = [stamp.start() for stamp in found[1:]] + [len(raw)]
        parts = [(int(stamp[1]), raw[stamp.end():end]) for stamp, end in zip(found, ends)]
        line = ''.join(part for _, part in parts).strip()
        if line and not CREDIT.match(line):
            rows.append((int(head[1]), int(head[1]) + int(head[2]), parts))
    return by_word(rows)


def sung_only(lyrics, title):
    """Without the credits and the title line some sources put between the lyrics."""
    if any(SILENT.search(line) for line in lyrics.lines):
        return EMPTY
    def extra(n, line):
        return CREDIT.match(line) or not n and ' - ' in line and squash(title) in squash(line)
    keep = [n for n, line in enumerate(lyrics.lines) if not extra(n, line)]
    if not any(lyrics.lines[n] for n in keep):
        return EMPTY
    return Lyrics(tuple(lyrics.times[n] for n in keep), tuple(lyrics.lines[n] for n in keep),
                  words=tuple(lyrics.words[n] for n in keep) if lyrics.words else ())


def parse_lrc(text):
    cues, plain, advance, expanded, timing = {}, [], 0, 0, {}
    for line in text.lstrip('\ufeff').replace('\0', '').splitlines():
        line = line.strip()
        tag = OFFSET.fullmatch(line)
        if tag:
            advance = int(tag[1])
            continue
        times, end = [], 0
        while (stamp := STAMP.match(line, end)):
            times.append(milliseconds(stamp))
            end = stamp.end()
        if not times and not line.startswith('['):
            plain.append(line)
        words, marks = word_cues(line[end:].strip())
        if len(times) == 1 and marks:
            timing[times[0]] = marks
        # A long line with thousands of stamps must not balloon on the bus.
        expanded += len(times) * (len(words.encode('utf-8')) + 16)
        if expanded > LIMIT:
            return EMPTY
        for ms in times:
            # Keep an explicit empty cue: it ends the line for instrumental gaps.
            group = cues.setdefault(ms, {})
            if words:
                group[words] = None
    if not cues:
        return Lyrics(plain='\n'.join(plain).strip())
    times = sorted(cues)
    words = tuple(tuple((ms - advance, at) for ms, at in timing.get(t, ())) if len(cues[t]) == 1 else () for t in times)
    return Lyrics(tuple(t - advance for t in times), tuple(' / '.join(cues[t]) for t in times),
                  words=words if any(words) else ())


def sidecar(url):
    if not isinstance(url, str) or not url or any(ord(c) < 32 for c in url):
        return None
    try:
        uri = urlsplit(url)
        path = unquote(uri.path, errors='strict')
        if (uri.scheme == 'file' and uri.netloc.lower() in ('', 'localhost') and not uri.query
                and not uri.fragment and path.startswith('/') and not path.startswith('//')
                and not path.endswith('/') and '\0' not in path and '..' not in Path(path).parts):
            return Path(path).with_suffix('.lrc')
    except (ValueError, UnicodeError):
        pass


def read_local(path):
    # An untrusted file: URI must not lead to a FIFO, symlink or unlimited read.
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
        with os.fdopen(fd, 'rb') as f:
            if stat.S_ISREG(os.fstat(fd).st_mode):
                data = f.read(LIMIT + 1)
                if len(data) <= LIMIT:
                    return data.decode('utf-8-sig', errors='replace')
    except OSError:
        pass
    return ''


def text(value):
    return ' '.join(value.split()) if isinstance(value, str) else ''


def local_lyrics(meta):
    path = sidecar(meta.get('xesam:url'))
    return parse_lrc(read_local(path)) if path else EMPTY


def query_for(pair, player):
    tags = player.title, player.artist, text(player.meta.get('xesam:album'))
    web = re.search('browser|firefox|chrom|brave|opera|vivaldi|edge|plasma-browser', pair[0], re.I)
    if not 1 <= player.length <= 86400 or web and not tags[2]:
        return None
    if any(not s and n < 2 or len(s) > 256 or re.search(r'[/\\]|www\.|(?:file|https?):|^unknown\b', s, re.I) for n, s in enumerate(tags)):
        return None
    return (*tags, round(player.length))


def plainer(title):
    short = re.sub(r'[(\[]([^)\]]*)[)\]]', lambda m: '' if EXTRA.search(m[1]) else m[0], title)
    head, *rest = short.split(' - ')
    short = ' - '.join([head, *(part for part in rest if not EXTRA.search(part))])
    return re.sub(r'\s+(?:feat|ft|featuring)\b\.?.*', '', short, flags=re.I).strip() or title


def squash(value):
    return re.sub(r'[\W_]+', '', unicodedata.normalize('NFKD', text(value)).casefold())


def lead_artist(artist):
    return re.split(r',|;|\s+(?:feat|ft|featuring)\b\.?|\s+[x×&]\s+', artist, maxsplit=1, flags=re.I)[0].strip() or artist


def load(url, limit=LIMIT, body=None, **headers):
    request = Request(url, data=json.dumps(body).encode() if body else None, headers={
        'User-Agent': 'AsciiWm/1 (https://github.com/Euroysx/asciiwm)', 'Accept': 'application/json',
        **({'Content-Type': 'application/json'} if body else {}), **headers})
    with urlopen(request, timeout=5) as response:
        data = response.read(limit + 1)
    return data if len(data) <= limit else b'null'


def fetch(url, limit=LIMIT, body=None, **headers):
    return json.loads(load(url, limit, body, **headers))


class Whole:
    """The real length of a song in Spotify, which takes its crossfade off every length it reports."""
    MOST = 13

    def __init__(self):
        self.cut, self.known = 0, {}

    def __call__(self, track, seconds):
        song = re.fullmatch(r'(?:/com/spotify/track/|spotify:track:)([0-9A-Za-z]{22})', track if isinstance(track, str) else '')
        if not song:
            return seconds
        if song[1] not in self.known:
            try:
                page = load('https://open.spotify.com/embed/track/' + song[1], Accept='text/html').decode('utf-8', 'replace')
                self.known = {song[1]: int(re.search(r'"duration":(\d{4,8})\b', page)[1]) / 1000}
            except (OSError, HTTPException, ValueError, TypeError):
                return seconds + self.cut
        cut = self.known[song[1]] - seconds
        if not -1 < cut < self.MOST:
            return seconds
        self.cut = max(0, cut)
        return self.known[song[1]]


whole = Whole()


def ask(path, limit, **fields):
    return fetch(f'https://lrclib.net/api/{path}?' + urlencode(fields), limit)


def read_answer(obj):
    if not isinstance(obj, dict) or obj.get('instrumental'):
        return EMPTY
    synced, plain, timed = (obj.get(key) for key in ('syncedLyrics', 'plainLyrics', 'lyricsfile'))
    if obj.get('hasWordSync') and isinstance(timed, str):
        lyrics = parse_words(timed)
        if lyrics.times:
            return lyrics
    lyrics = parse_lrc(synced) if isinstance(synced, str) else EMPTY
    if not lyrics.times and isinstance(plain, str):
        return Lyrics(plain=plain.replace('\0', '').strip())
    return lyrics


def near(obj, duration, room=2):
    try:
        return math.isclose(float(obj.get('duration')), duration, abs_tol=room)
    except (TypeError, ValueError):
        return False


def retry_after(header):
    try:
        return max(1, int(header))
    except (ValueError, TypeError):
        try:
            return max(1, parsedate_to_datetime(header).timestamp() - time.time())
        except (ValueError, TypeError, OverflowError, OSError):
            return 60


def lrclib(title, artist, album, duration):
    lead, name = lead_artist(artist), plainer(title)
    search = queue.Queue()

    def look():
        try:
            search.put((ask('search', 8*LIMIT, track_name=name, artist_name=lead), None))
        except Exception as error:
            search.put((None, error))
    threading.Thread(target=look, daemon=True).start()
    exact, failed = EMPTY, None
    if album:
        try:
            obj = ask('get', LIMIT, track_name=title, artist_name=artist, album_name=album, duration=duration)
        except HTTPError as error:
            obj = None
            if error.code != 404:
                failed = error
            error.close()
        except (OSError, HTTPException, ValueError) as error:
            obj, failed = None, error
        if (isinstance(obj, dict) and near(obj, duration)
                and all(squash(obj.get(key)) == squash(want) for key, want in
                        (('trackName', title), ('artistName', artist), ('albumName', album)))):
            if obj.get('instrumental'):
                return EMPTY
            exact = read_answer(obj)
            if exact.words:
                return exact
    found, error = search.get()
    if error:
        if exact != EMPTY:
            return exact
        raise error
    best, score = exact, (0, 0, 0)
    for obj in found if isinstance(found, list) else ():
        if not isinstance(obj, dict) or obj.get('instrumental') or not near(obj, duration):
            continue
        theirs = text(obj.get('trackName'))
        if squash(plainer(theirs)) != squash(name) or squash(lead) not in squash(obj.get('artistName')):
            continue
        rank = (2 if obj.get('hasWordSync') else 1 if obj.get('syncedLyrics') else 0,
                squash(theirs) == squash(title), -abs(float(obj['duration']) - duration))
        if best != EMPTY and rank <= score or exact.times and rank[0] < 2:
            continue
        lyrics = read_answer(obj)
        if lyrics == EMPTY or exact.times and not lyrics.words:
            continue
        best, score = lyrics, rank
    if failed and not best.times:
        raise failed
    return best


class Busy(Exception):
    """A source asked us to slow down."""


def same_song(name, artist, seconds, query):
    title, lead, _, duration = query
    return (near(dict(duration=seconds), duration) and squash(plainer(text(name))) == squash(plainer(title))
            and squash(lead_artist(lead)) in squash(artist))


def closest(songs, seconds, duration, most):
    return sorted(songs, key=lambda song: abs(seconds(song) - duration))[:most]


def netease(title, artist, album, duration):
    query = title, artist, album, duration
    base, site = 'https://music.163.com/api/', dict(Referer='https://music.163.com/')
    obj = fetch(base + 'search/get?' + urlencode(dict(type=1, limit=10, s=f'{lead_artist(artist)} {plainer(title)}')), **site)
    if obj['code'] != 200:
        raise Busy
    best = EMPTY
    songs = [s for s in (obj.get('result') or {}).get('songs') or ()
             if same_song(s['name'], ' '.join(a['name'] for a in s['artists']), s['duration'] / 1000, query)]
    for song in closest(songs, lambda s: s['duration'] / 1000, duration, 3):
        got = fetch(base + 'song/lyric/v1?' + urlencode(dict(id=int(song['id']), cp='false', lv=0, kv=0, tv=0, rv=0,
                                                            yv=0, ytv=0, yrv=0)), **site)
        words, lines = ((got.get(key) or {}).get('lyric') or '' for key in ('yrc', 'lrc'))
        lyrics = sung_only(parse_yrc(words), title)
        if lyrics.times:
            return lyrics
        if not best.times:
            best = sung_only(parse_lrc(lines), title)
    return best


def qq_music(title, artist, album, duration):
    query, site = (title, artist, album, duration), dict(Referer='https://y.qq.com/')
    want = dict(num_per_page=10, page_num=1, search_type=0, query=f'{lead_artist(artist)} {plainer(title)}')
    obj = fetch('https://u.y.qq.com/cgi-bin/musicu.fcg', body=dict(req=dict(
        module='music.search.SearchCgiService', method='DoSearchForQQMusicDesktop', param=want)), **site)['req']
    if obj['code']:
        raise Busy
    songs = [s for s in obj['data']['body']['song']['list']
             if same_song(s['name'], ' '.join(a['name'] for a in s['singer']), s['interval'], query)]
    for song in closest(songs, lambda s: s['interval'], duration, 2):
        got = fetch('https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?' + urlencode(dict(
            format='json', nobase64=1, g_tk=5381, songmid=song['mid'])), **site)
        lyrics = sung_only(parse_lrc(unescape(got.get('lyric') or '')), title)
        if lyrics.times:
            return lyrics
    return EMPTY


def in_step(a, b):
    """Whether two versions sing the same lines at the same times."""
    def places(lyrics):
        seen, out = {}, {}
        for start, line in zip(lyrics.times, lyrics.lines):
            key = squash(line)
            if len(key) > 6:
                seen[key] = seen.get(key, 0) + 1
                out[key, seen[key]] = start
        return out
    first, second = places(a), places(b)
    gaps = [first[key] - second[key] for key in first if key in second]
    if len(gaps) < 4:
        return False
    middle = median(gaps)
    return abs(middle) < 600 and median(abs(gap - middle) for gap in gaps) < 500


def other_lengths(title, artist, album, duration):
    """Lyrics of a longer or shorter upload, when most uploads around our length have the same timing.

    Then only the end differs. One upload alone can be many seconds off.
    """
    found = ask('search', 8*LIMIT, track_name=plainer(title), artist_name=lead_artist(artist))
    versions = []
    for obj in found if isinstance(found, list) else ():
        if not isinstance(obj, dict) or not isinstance(obj.get('duration'), (int, float)) or not obj.get('syncedLyrics'):
            continue
        if 2 < abs(obj['duration'] - duration) <= 20 and same_song(
                obj.get('trackName'), obj.get('artistName'), duration, (title, artist, album, duration)):
            versions.append((obj['duration'], read_answer(obj)))
    apart = []
    for version in sorted(versions, key=lambda v: (abs(v[0] - duration), not v[1].words)):
        if all(abs(version[0] - other[0]) > 2 for other in apart):
            apart.append(version)
    teams = [[a, *(b for b in apart if b is not a and in_step(a[1], b[1]))] for a in apart]
    team = max(teams, key=len, default=[])
    lengths = [seconds for seconds, _ in team]
    if len(team) < 2 or len(team) * 2 <= len(apart) or not min(lengths) < duration < max(lengths):
        return EMPTY
    return team[0][1]


class Deezer:
    """Its visitors' pass is good for six minutes."""
    __name__ = 'deezer'
    QUERY = ('query L($id: String!) {track(trackId: $id) {lyrics {text synchronizedLines {line milliseconds duration} '
             'synchronizedWordByWordLines {start end words {start word}}}}}')

    def __init__(self):
        self.token, self.until = None, 0

    def __call__(self, title, artist, album, duration):
        query = title, artist, album, duration
        found = fetch('https://api.deezer.com/search?' + urlencode(dict(limit=10, q=f'{lead_artist(artist)} {plainer(title)}')))
        if found.get('error'):
            raise Busy
        songs = [s for s in found['data'] if same_song(s['title'], s['artist']['name'], s['duration'], query)]
        for song in closest(songs, lambda s: s['duration'], duration, 1):
            if not self.token or time.monotonic() > self.until:
                self.token = fetch('https://auth.deezer.com/login/anonymous?jo=p&rto=c')['jwt']
                self.until = time.monotonic() + 240
            got = fetch('https://pipe.deezer.com/api', body=dict(operationName='L', query=self.QUERY,
                        variables=dict(id=str(song['id']))), Authorization='Bearer ' + self.token)
            return self.read((got['data']['track'] or {}).get('lyrics') or {})
        return EMPTY

    @staticmethod
    def read(obj):
        rows = [(int(row['start']), int(row['end']), [(int(w['start']), w['word'] + ' ') for w in row['words']])
                for row in obj.get('synchronizedWordByWordLines') or () if row['words']]
        lyrics = by_word(rows) if rows else EMPTY
        if lyrics.times:
            return lyrics
        cues = {}
        for row in obj.get('synchronizedLines') or ():
            start = int(row['milliseconds'])
            cues[start] = text(row['line'])
            cues.setdefault(start + int(row['duration']), '')
        if cues:
            times = sorted(cues)
            return Lyrics(tuple(times), tuple(cues[ms] for ms in times))
        return Lyrics(plain=(obj.get('text') or '').replace('\0', '').replace('\r', '').strip())


deezer = Deezer()


def lyrics_ovh(title, artist, album, duration):
    got = fetch('https://api.lyrics.ovh/v1/' + '/'.join(quote(s, safe='') for s in (lead_artist(artist), plainer(title))))
    words = got.get('lyrics') if isinstance(got, dict) else None
    if not isinstance(words, str):
        return EMPTY
    return Lyrics(plain=re.sub(r'\AParoles de la chanson .*\n', '', words.replace('\0', '').replace('\r', '')).strip())


class Provider:
    """Worker only. Keep one result in memory, including misses, not a history.

    Word times from Deezer win: they stay within a few hundredths of the voice, those of LRCLIB can be
    half a second off. The others hear about a song only when these two have no timed lyrics or take long.
    """
    FIRST, MORE, LAST = (lrclib, deezer), (netease, qq_music), (other_lengths, lyrics_ovh)
    PATIENCE, LONGEST, FOR_WORDS, FOR_DEEZER = 2.5, 16, 1.5, 5

    def __init__(self):
        self.lock = threading.Lock()
        self.key, self.result = None, EMPTY
        self.until = 0
        self.rest = {}
        self.sure, self.settled = True, set()

    def lookup(self, query, current=lambda: True, early=lambda lyrics: None):
        """early gets timed lyrics that can be shown while a better source is still asked."""
        with self.lock:
            if not current():
                return EMPTY
            if self.key == query and time.monotonic() < self.until:
                return self.result
            if self.key != query:
                self.key, self.result, self.settled = query, EMPTY, set()
            self.until = 0
            result, sure = self.search(query, current, early)
            if current():
                self.result, self.sure, self.until = result, sure, time.monotonic() + (600 if sure else 5)
            return result

    def search(self, query, current, early):
        answers, waiting, best, sure = queue.Queue(), set(), self.result, True
        worth = 0
        steps = [[s for s in step if s not in self.settled] for step in (self.FIRST, self.MORE, self.LAST)]
        end = time.monotonic() + self.LONGEST
        patience = 0
        while current():
            now = time.monotonic()
            if steps and (not waiting or now >= patience and len(steps) == 2) and not best.times:
                step = steps.pop(0)
                for source in step:
                    if source is lyrics_ovh and best != EMPTY:
                        continue
                    if now < self.rest.get(source, 0):
                        sure = False
                        continue
                    threading.Thread(target=self.ask, args=(source, query, answers), daemon=True).start()
                    waiting.add(source)
                patience = now + self.PATIENCE
                continue
            if not waiting:
                break
            if now >= end:
                return best, best.times != ()
            try:
                source, lyrics, known = answers.get(timeout=max(.01, min(.25, end - now)))
            except queue.Empty:
                continue
            waiting.discard(source)
            sure = sure and known
            if known:
                self.settled.add(source)
            rank = (4 if source is deezer else 3) if lyrics.words else (2 if source is lrclib else 1) if lyrics.times else 0
            if rank > worth or best == EMPTY:
                best, worth = lyrics, rank
                if lyrics.times and deezer in waiting:
                    early(lyrics)
            if worth == 4 or worth == 3 and deezer not in waiting:
                break
            if lyrics.times:
                end = min(end, time.monotonic() + (self.FOR_DEEZER if deezer in waiting else self.FOR_WORDS))
        return best, sure or bool(best.times)

    def ask(self, source, query, answers):
        lyrics, known = EMPTY, False
        try:
            lyrics, known = source(*query), True
        except HTTPError as error:
            known = error.code == 404
            if error.code in (403, 429, 503):
                self.rest[source] = (time.monotonic() + retry_after((error.headers or {}).get('Retry-After', ''))
                                     + random.uniform(0.5, 3))
            error.close()
        except Busy:
            self.rest[source] = time.monotonic() + 60
        except (OSError, HTTPException, ValueError, TypeError, LookupError, AttributeError, OverflowError, RecursionError):
            pass
        answers.put((source, lyrics, known))


PROVIDER = Provider()
AGAIN = 8, 25, 65


def heard_late(run=sp.check_output):
    """How long the sound takes to the speaker, in milliseconds. Bluetooth adds the most."""
    def ask(*args):
        try:
            return run(args, stdin=sp.DEVNULL, stderr=sp.DEVNULL, timeout=2, text=True).strip()
        except (OSError, sp.SubprocessError, UnicodeError):
            return ''
    late, sink = [0.], ask('pactl', 'get-default-sink')
    if not sink or sink.startswith('-'):
        return 0
    try:
        for obj in json.loads(ask('pw-dump', sink) or '[]'):
            for row in ((obj.get('info') or {}).get('params') or {}).get('Latency') or ():
                if row.get('direction') == 'Input':
                    late.append(row.get('maxNs', 0) / 1e6)
        if not any(late):
            for row in json.loads(ask('pactl', '-f', 'json', 'list', 'sinks') or '[]'):
                if row.get('name') == sink:
                    late.append(float((row.get('latency') or {}).get('actual', 0)) / 1e3)
    except (ValueError, TypeError, AttributeError):
        pass
    return round(min(2000, max(late)))


STATUSES = ('Playing', 'Paused', 'Stopped')


class Player:
    """A position sample and monotonic anchor, independent for each (name, bus)."""
    def __init__(self):
        self.status, self.meta = 'Stopped', {}
        self.title = self.artist = ''
        self.length, self.rate, self.anchor = 0.0, 1.0, 0.0
        self.sample = self.identity = None
        self.revision = 0
        self.pending = self.dirty = False
        self.subscription = None

    def position(self, now):
        if self.sample is None:
            return None
        pos = self.sample
        if self.status == 'Playing':
            pos += (now - self.anchor) * self.rate
        return max(0.0, min(pos, self.length) if self.length else pos)

    def update(self, props, now):
        pos = self.position(now)
        self.revision += 1
        if 'Metadata' in props:
            meta = props['Metadata']
            self.meta = meta if isinstance(meta, dict) else {}
            self.title = text(self.meta.get('xesam:title'))
            artists = self.meta.get('xesam:artist')
            self.artist = ', '.join(filter(None, map(text, artists))) if isinstance(artists, list) else text(artists)
            length = self.meta.get('mpris:length')
            self.length = length / 1e6 if isinstance(length, int) and length > 0 else 0.0
            identity = (self.meta.get('mpris:trackid'), self.meta.get('xesam:url'), self.title,
                        self.artist, self.meta.get('xesam:album'), self.length)
            if identity != self.identity:
                self.identity, pos = identity, None
        status = props.get('PlaybackStatus', self.status)
        self.status = status if status in STATUSES else 'Stopped'
        rate = props.get('Rate', self.rate)
        self.rate = rate if isinstance(rate, (float, int)) and math.isfinite(rate) else 1.0
        if 'Position' in props:
            raw = props['Position']
            pos = raw / 1e6 if isinstance(raw, int) and raw >= 0 else None
        self.sample = None if self.status == 'Stopped' else pos
        self.anchor = now


def choose(players, manual):
    if manual in players:
        return manual
    return min(players, default=None, key=lambda p: (STATUSES.index(players[p].status),
               not p[0].lower().startswith('spotify'), p))


DBUS = 'org.freedesktop.DBus'
PROPS = DBUS + '.Properties'
MPRIS = 'org.mpris.MediaPlayer2.'
PLAYER = MPRIS + 'Player'
PATH = '/org/mpris/MediaPlayer2'
PULSE = 'io.github.euroysx.AsciiWm.Pulse'
PEER = '/io/github/euroysx/AsciiWm/Pulse'


def addresses():
    # Same playerctl-compatible addresses as desktop_data.players(), including
    # empty buses: NameOwnerChanged will tell us when their first player starts.
    current = os.getenv('DBUS_SESSION_BUS_ADDRESS')
    if current:
        yield current
    runtime = Path(os.getenv('XDG_RUNTIME_DIR', '/nonexistent'))
    for path in [runtime/'bus', *runtime.glob('asciiwm-canvas-*.bus')]:
        addr = 'unix:path=' + str(path)
        try:
            if (addr != (current or '').split(',guid=', 1)[0]
                    and path.is_socket() and path.stat().st_uid == os.getuid()):
                yield addr
        except OSError:
            pass


class Tracker:
    def __init__(self, callback):
        self.callback = callback
        self.mode, self.offset, self.late = 'local', 0, 0
        self.listened = self.tries = 0
        self.missing = False
        self.running = False
        self.players, self.buses = {}, {}
        self.manual = self.session = None
        self.key = self.token = self.topic = self.answer = None
        self.waiting = set()
        self.lyrics = EMPTY
        self.timer = self.claim = 0
        self.sync = 0

    def start(self):
        if self.running:
            return
        from gi.repository import Gio, GLib
        self.gio, self.glib = Gio, GLib
        self.cancel = Gio.Cancellable()
        self.running = True
        self.refresh()
        self._publish()

    def stop(self):
        if not self.running:
            return
        self.running = False
        self.cancel.cancel()
        self._release()
        if self.timer:
            self.glib.source_remove(self.timer)
            self.timer = 0
        for bus in list(self.buses.values()):
            if bus is not None:
                bus.close(None)
        self.players.clear()
        self.buses.clear()
        self.session = self.manual = self.key = None
        self.lyrics = EMPTY

    def configure(self, lyrics='local', offset=0):
        if lyrics not in ('off', 'local', 'online'):
            raise ValueError('lyrics must be off, local or online')
        offset = int(offset)
        if (lyrics, offset) == (self.mode, self.offset):
            return
        self.mode, self.offset = lyrics, offset
        self._publish()

    def select(self, pair):
        self.manual = pair if pair in self.players else None
        self._signal('Selected', '(ss)', self.manual or ('', ''))
        self._publish()
        if self.manual in self.players:
            self._read(self.manual)

    def cover(self):
        p = self.players.get(choose(self.players, self.manual))
        url = p.meta.get('mpris:artUrl') if p else None
        return url if isinstance(url, str) and len(url) < 4096 else ''

    def searching(self):
        return bool(self.topic) and self.answer is None and self.lyrics == EMPTY

    def seek(self, seconds):
        pair = choose(self.players, self.manual)
        p = self.players.get(pair)
        if not self.running or not p or p.status == 'Stopped':
            return
        where, track = max(0, round(min(seconds, p.length or seconds) * 1e6)), p.meta.get('mpris:trackid')
        if isinstance(track, str) and self.glib.Variant.is_object_path(track):
            method, args = 'SetPosition', self.glib.Variant('(ox)', (track, where))
        else:
            now = p.position(time.monotonic())
            if now is None:
                return
            method, args = 'Seek', self.glib.Variant('(x)', (where - round(now * 1e6),))

        def moved(_reply):
            self.glib.timeout_add(260, again)

        def again():
            if self.running and self.players.get(pair) is p:
                self._read(pair)
            return False
        self._call(self.buses[pair[1]], MPRIS + pair[0], PATH, PLAYER, method, args, '()', moved)
        p.update({'Position': where}, time.monotonic())
        self.sync = time.monotonic() + 1
        self._publish()

    def refresh(self):
        if not self.running:
            return
        flags = self.gio.DBusConnectionFlags
        for addr in addresses():
            if addr not in self.buses:
                self.buses[addr] = None
                self.gio.DBusConnection.new_for_address(addr, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION,
                    None, self.cancel, self._connected, (addr, self.cancel))
        for pair in list(self.players):
            self._read(pair)

    def _connected(self, _source, result, context):
        addr, cancel = context
        try:
            bus = self.gio.DBusConnection.new_for_address_finish(result)
        except self.glib.Error:
            if not cancel.is_cancelled():
                self.buses.pop(addr, None)
            return
        if cancel.is_cancelled():
            bus.close(None)
            return
        # Alias addresses can identify the same bus. Subscribe only once.
        duplicate = next((b for b in self.buses.values() if b and b.get_guid() == bus.get_guid()), None)
        if duplicate:
            bus.close(None)
            bus = duplicate
        else:
            self.buses[addr] = bus
            bus.connect('closed', self._closed, addr)
        if addr == os.getenv('DBUS_SESSION_BUS_ADDRESS'):
            self.session = bus
            bus.signal_subscribe(None, PULSE, None, PEER, None, 0, self._peer)
            self._signal('Ask', '()', ())
        if duplicate:
            return
        bus.signal_subscribe(DBUS, DBUS, 'NameOwnerChanged', '/org/freedesktop/DBus', None, 0, self._owner, addr)

        def listed(reply):
            if reply and self.buses.get(addr) is bus:
                for name in reply[0]:
                    if name.startswith(MPRIS):
                        self._add((name[len(MPRIS):], addr))
        self._call(bus, DBUS, '/org/freedesktop/DBus', DBUS, 'ListNames', None, '(as)', listed)

    def _closed(self, bus, _vanished, _error, addr):
        if self.buses.get(addr) is not bus:
            return
        del self.buses[addr]
        if bus is self.session:
            self.session = None
        for pair in list(self.players):
            if pair[1] == addr:
                self._remove(pair)
        self._publish()

    def _call(self, bus, name, path, iface, method, args, signature, done):
        def finish(conn, result):
            try:
                reply = conn.call_finish(result).unpack()
            except self.glib.Error:
                reply = None
            done(reply)
        bus.call(name, path, iface, method, args, self.glib.VariantType.new(signature),
                 self.gio.DBusCallFlags.NO_AUTO_START, 1500, self.cancel, finish)

    def _owner(self, bus, _sender, _path, _iface, _member, args, addr):
        name, old, new = args.unpack()
        if self.buses.get(addr) is not bus or not name.startswith(MPRIS):
            return
        pair = name[len(MPRIS):], addr
        if old:
            self._remove(pair)
        if new:
            self._add(pair)
        self._publish()

    def _add(self, pair):
        if pair not in self.players:
            p = self.players[pair] = Player()
            p.subscription = self.buses[pair[1]].signal_subscribe(MPRIS + pair[0], None, None, PATH,
                                                                None, 0, self._event, pair)
            self._read(pair)

    def _remove(self, pair):
        p = self.players.pop(pair, None)
        if p and self.buses.get(pair[1]):
            self.buses[pair[1]].signal_unsubscribe(p.subscription)
        if pair == self.manual:
            self.manual = None

    def _event(self, bus, _sender, _path, iface, member, args, pair):
        if pair not in self.players or self.buses.get(pair[1]) is not bus:
            return
        if iface == PLAYER and member == 'Seeked' and args.get_type_string() == '(x)':
            changes = {'Position': args[0]}
        elif iface == PROPS and member == 'PropertiesChanged' and args.get_type_string() == '(sa{sv}as)':
            interface, changes, invalid = args.unpack()
            if interface != PLAYER:
                return
            changes.update(dict.fromkeys(invalid))
            if not changes.keys() & {'Rate', 'PlaybackStatus', 'Position', 'Metadata'}:
                return
        else:
            return
        self.players[pair].update(changes, time.monotonic())
        if 'Position' not in changes or changes['Position'] is None:
            self._read(pair)
        self._publish()

    def _read(self, pair):
        p = self.players[pair]
        if p.pending:
            p.dirty = True
            return
        p.pending, p.dirty = True, False
        revision = p.revision

        def received(reply):
            if self.players.get(pair) is not p:
                return
            p.pending = False
            # An intervening seek or metadata event wins over the old reply.
            stale = revision != p.revision
            if reply and not stale:
                p.update(reply[0], time.monotonic())
            if p.dirty or (stale and p.identity is None):
                self._read(pair)
            self._publish()
        self._call(self.buses[pair[1]], MPRIS + pair[0], PATH, PROPS, 'GetAll',
                   self.glib.Variant('(s)', (PLAYER,)), '(a{sv})', received)

    def _tick(self):
        pair = choose(self.players, self.manual)
        now = time.monotonic()
        if pair and now >= self.sync:
            self.sync = now + 2
            self._read(pair)
        if now >= self.listened:
            self.listened = now + 5
            self._listen()
        self._publish()
        return bool(self.timer)

    def _publish(self):
        if not self.running:
            return
        pair = choose(self.players, self.manual)
        p = self.players.get(pair) or Player()
        if p.status == 'Playing':
            if not self.timer:
                self.sync = time.monotonic() + 2
                self.timer = self.glib.timeout_add(125, self._tick)
        elif self.timer:
            self.glib.source_remove(self.timer)
            self.timer = 0
        key = (pair, p.identity, self.mode) if p.status != 'Stopped' and self.mode != 'off' else None
        if key != self.key:
            self._release()
            self.key, self.lyrics, self.missing = key, EMPTY, False
            if key:
                self.token = object()
                self._load(self.token, pair, p)
        pos = p.position(time.monotonic())
        ahead = self.offset - self.late
        previous, line, following = self.lyrics.at(pos, ahead)
        options = sorted(self.players, key=lambda item: (not item[0].lower().startswith('spotify'), item))
        self.callback(dict(player=pair, players=options,
                           status=p.status, title=p.title, artist=p.artist, length=p.length, position=pos or 0.0,
                           previous=previous, line=line, next=following, plain=self.lyrics.plain,
                           scene=self.lyrics.scene(pos, ahead), missing=self.missing))

    def lyric_time(self):
        p = self.players.get(choose(self.players, self.manual))
        pos = p.position(time.monotonic()) if p else None
        return None if pos is None else pos * 1000 + self.offset - self.late

    def _listen(self):
        def run():
            late = heard_late()
            self.glib.idle_add(heard, late)

        def heard(late):
            if self.running and abs(late - self.late) >= 5:
                self.late = late
                self._publish()
        threading.Thread(target=run, daemon=True).start()

    def _load(self, token, pair, p):
        meta = p.meta
        query, seconds = query_for(pair, p) if self.mode == 'online' else None, p.length

        def run():
            lyrics = local_lyrics(meta)
            if token is self.token:
                if lyrics == EMPTY and query:
                    length = round(whole(meta.get('mpris:trackid'), seconds))
                    self.glib.idle_add(self._online, token, (*query[:3], length))
                else:
                    self.glib.idle_add(self._loaded, token, lyrics)
        threading.Thread(target=run, daemon=True).start()

    def _loaded(self, token, lyrics):
        if token is self.token and self.running:
            self.lyrics = lyrics
            self._publish()

    def _release(self):
        self.token = None
        if self.claim:
            self.gio.bus_unown_name(self.claim)
            self.claim = 0
        self.topic = self.answer = None
        self.waiting = set()
        self.tries = 0

    # Bar and card share a selection and coalesce concurrent online lookups
    # on their own session bus. No state files or persistent track history.
    def _signal(self, member, signature, values, dest=None):
        if self.session and not self.session.is_closed():
            self.session.emit_signal(dest, PEER, PULSE, member, self.glib.Variant(signature, values))

    def _peer(self, bus, sender, _path, _iface, member, args):
        if bus is not self.session or sender == bus.get_unique_name():
            return
        kind = args.get_type_string()
        if member == 'Ask' and self.manual:
            self._signal('Selected', '(ss)', self.manual, sender)
        elif member == 'Selected' and kind == '(ss)':
            self.manual = args.unpack() if args[0] else None
            self._publish()
        elif member == 'Want' and kind == '(s)' and args[0] == self.topic:
            if self.answer is None:
                self.waiting.add(sender)
            else:
                self._share(sender)
        elif member == 'Answer' and kind == '(saxasss)' and args[0] == self.topic and args.get_size() <= 2*LIMIT:
            _, times, lines, plain, words = args.unpack()
            words = tuple(tuple(map(tuple, line)) for line in json.loads(words))
            if len(times) == len(lines) and len(words) in (0, len(lines)):
                self.answer = Lyrics(tuple(times), tuple(lines), plain, words)
                self.missing = self.answer == EMPTY
                self._loaded(self.token, self.answer)

    def _share(self, dest):
        lyrics = self.answer
        self._signal('Answer', '(saxasss)', (self.topic, lyrics.times, lyrics.lines, lyrics.plain,
                                           json.dumps(lyrics.words)), dest)

    def _online(self, token, query):
        if token is not self.token:
            return

        def ready(lyrics, sure):
            if token is self.token:
                self.missing = lyrics == EMPTY
                if not lyrics.times and not sure and self.tries < len(AGAIN):
                    self.glib.timeout_add_seconds(AGAIN[self.tries], again)
                    self.tries += 1
                    self._loaded(token, lyrics)
                    return
                self.answer = lyrics
                for sender in self.waiting:
                    self._share(sender)
                self.waiting.clear()
                self._loaded(token, lyrics)

        def run():
            answer = PROVIDER.lookup(query, lambda: token is self.token,
                                     lambda lyrics: self.glib.idle_add(self._loaded, token, lyrics))
            if token is self.token:
                self.glib.idle_add(ready, answer, PROVIDER.sure)

        def again():
            if token is self.token and self.running:
                threading.Thread(target=run, daemon=True).start()
            return False

        def acquired(*_):
            if token is self.token and self.answer is None:
                threading.Thread(target=run, daemon=True).start()

        def queued(*_):
            if token is self.token:
                self._signal('Want', '(s)', (self.topic,), self.topic)

        if self.session:
            self.topic = PULSE + '.q' + sha256(json.dumps(query).encode()).hexdigest()
            self.claim = self.gio.bus_own_name_on_connection(self.session, self.topic,
                         self.gio.BusNameOwnerFlags.NONE, acquired, queued)
        else:
            acquired()
