"""Fixed-size media control. Audio drives ink only, not layout or playback time."""
import ctypes as ct
import math
import time

import cairo
from gi.repository import Gtk, Pango, PangoCairo, GLib
import awmlib as dl
import lang
from bar_lyrics import LOOKS, Strip, View
from frame_beat import Frames
from kit import cairo_rgba
from pulse_pcm import PCM
from pulse_track import MUSIC, Tracker, sung


SILENT = (0.,) * 16


def stamp(seconds):
    minutes, seconds = divmod(int(seconds or 0), 60)
    return f'{minutes}:{seconds:02d}'


class Pulse(Gtk.DrawingArea):
    def __init__(self, bar, tall, sock):
        super().__init__(content_height=30, valign=Gtk.Align.CENTER)
        self.bar, self.tall = bar, tall
        self.options, self.state, self.layouts, self.strips = {}, {}, {}, {}
        self.look = None
        self.active = self.stopped = self.over = self.glow = self.shakes = self.rides = False
        self.frames = Frames(sock, self.schedule)
        self.target = self.bands = SILENT
        self.current = self.old = ('', None)
        self.loud, self.beat, self.reached = False, 0, None
        self.last = self.changed = self.attack = self.hit = self.sampled = 0.
        self.punch = 0.
        self.ticking = self.pending = 0
        self.told = 0.
        self.samples = (0.,)*64
        lib = getattr(bar.skin, 'lib', None)
        self.levels = PCM(self.signal, getattr(lib, 'strip_spectrum', None))
        self.tracker = Tracker(self.track)
        self.send = getattr(lib, 'strip_audio', None)
        if self.send:
            self.send.argtypes = [ct.POINTER(ct.c_float), ct.c_float]
            self.send.restype = None
        self.form = getattr(lib, 'strip_shape', None)
        if self.form:
            self.form.argtypes, self.form.restype = [ct.c_int], None
        self.set_draw_func(self.draw)
        self.compact(0)
        for event in ('map', 'unmap'):
            self.connect(event, self.schedule)

    def compact(self, level):
        self.set_visible(not self.tall and level < 2)
        self.set_content_width(28 if self.tall else 192 if level else 354)

    def start(self):
        self.configure()
        self.tracker.start()

    def stop(self):
        self.stopped = True
        self.tracker.stop()
        self.levels.stop()

    def configure(self):
        self.options = dl.pulse_prefs()
        self.reduced = self.options['pulse_reduce']
        if self.form:
            self.form(list(dl.SPECTRUM_STYLES).index(self.options['pulse_shape']))
        look = LOOKS.get(self.options['pulse_bar_style'])
        if look is not self.look:
            self.look, self.changed = look, time.monotonic()
            self.strips.clear()
            if self.beat:
                GLib.source_remove(self.beat)
                self.beat = 0
            self.animate()
        self.tracker.configure(lyrics=self.options['pulse_lyrics'] if 'media' not in self.bar.hidden else 'off',
                               offset=self.options['pulse_timing'])
        self.schedule()
        self.queue_draw()

    def schedule(self, *_):
        # fit() may map and unmap the same element several times in one turn.
        if not self.pending:
            self.pending = GLib.idle_add(self.reconcile)

    def reconcile(self):
        self.pending = 0
        if self.stopped:
            return False
        awake = bool(self.send) and not self.reduced and self.state.get('status') == 'Playing'
        self.glow = (awake and not self.tall and self.get_mapped() and self.bar.ascii
                     and self.options['pulse_spectrum'])
        self.shakes = awake and self.options['pulse_frames'] and not self.frames.deaf
        self.rides = awake and not self.tall and self.get_mapped() and bool(self.look and self.look.listens)
        active = self.glow or self.shakes or self.rides
        if active != self.active:
            self.active = active
            self.levels.set_listening(active)
            if not active:
                self.target = SILENT
                self.hit = self.punch = 0.
                if self.get_mapped():
                    self.animate()
                else:
                    self.bands = SILENT
                    if self.send:
                        self.send((ct.c_float * 64)(), 0.)
                        self.bar.skin.queue_draw()
        return False

    def track(self, state):
        if self.stopped:
            return
        bar = self.bar
        self.levels.late = self.tracker.late
        previous, self.state = self.state, state
        bar.player = state.get('player')
        bar.sung(state)
        playing = state.get('status') == 'Playing'
        visible = bool(bar.player and state.get('status') in ('Paused', 'Playing'))
        if visible != bar.wanted.get('media', False):
            bar.want(media=visible)
            bar.fit()
        if previous.get('status') != state.get('status'):
            self.schedule()
            bar.media_ring.symbol('pause' if playing else 'play_arrow', 'STOP' if playing else 'PLAY')
        length = state.get('length') or 0
        bar.media_ring.update((state.get('position') or 0) / length if length else 0)
        if state.get('missing') != previous.get('missing'):
            self.told = time.monotonic() if state.get('missing') else 0.
        if visible:
            self.caption()
            if stamp(state.get('position')) != stamp(previous.get('position')) or any(
                    previous.get(k) != state.get(k) for k in ('title', 'artist', 'status', 'scene')):
                self.queue_draw()
            if self.singing():
                if self.reduced:
                    self.queue_draw()
                elif not self.beat:
                    self.beat = GLib.timeout_add(33 if self.look else 66, self.sing)

    def singing(self):
        line, scene = self.current
        if not scene or self.stopped or line == MUSIC or self.state.get('status') != 'Playing' or not self.get_mapped():
            return False
        if self.look and (self.look.live or (self.tracker.lyric_time() or 0) - scene['start'] < 1500):
            return True
        wide = self.get_width()
        return bool(scene['words']) or self.layout(line, 13, None).get_pixel_size()[0] > wide - 2*self.padding(wide) - 6

    def sing(self):
        if self.singing() and not self.reduced:
            line, scene = self.current
            now = self.tracker.lyric_time() or 0
            reached = line, now // 30 if self.look else round(sung(scene['words'], now) * 3) if scene['words'] else now // 100
            if reached != self.reached and not self.ticking:
                self.reached = reached
                self.queue_draw()
            return True
        self.beat = 0
        return False

    def hover(self, over):
        self.over = over
        self.caption()
        self.queue_draw()

    def caption(self):
        s = self.state
        title = s.get('title') or s.get('artist') or ''
        scene = None if self.over else s.get('scene')
        if not scene and not self.over and self.told and time.monotonic() - self.told < 5:
            title = str(lang.t('No lyrics available'))
        line = (scene['line'], scene) if scene else (title, None)
        if line != self.current:
            self.old, self.current = self.current, line
            self.changed = time.monotonic()
            self.animate()

    def signal(self, frame, hit):
        if self.stopped or not self.active:
            return
        if self.shakes:
            self.frames.play(frame, hit, dl.shade(self.bar.accent), 1. if self.options['pulse_mode'] == 'full' else .55)
        if not self.glow and not self.rides:
            if self.loud:
                self.animate()
            return
        self.samples = frame if len(frame) == 64 else (0.,)*64
        bands = tuple(max(self.samples[i:i+4]) for i in range(0,64,4))
        self.target, self.sampled = bands, time.monotonic()
        if hit:
            self.attack, self.hit = self.sampled, hit
        if max(bands) or max(self.bands) or hit:
            self.animate()

    def animate(self):
        if not self.ticking and self.get_mapped():
            self.ticking = self.add_tick_callback(self.frame)

    def frame(self, _area, _clock):
        now = time.monotonic()
        dt, self.last = min(.06, now - self.last), now
        if now - self.sampled > .18 or self.reduced:
            self.target = SILENT
        full = self.options['pulse_mode'] == 'full'
        attack, release = (112, 24) if full else (47, 13)

        def follow(a, b):
            v = b + (a - b) * math.exp(-dt * (attack if b > a else release))
            return v if v > .008 and not self.reduced else 0.
        self.bands = tuple(map(follow, self.bands, self.target))
        age = now - self.attack
        if age > .58 or self.reduced:
            self.hit = 0.
        self.punch = self.hit * max(0., 1. - age/.245)**2 if full else 0.
        moving = bool(max(self.bands) or self.hit)
        if self.send and (moving or self.loud):
            self.loud = moving
            skin = self.bar.skin
            gain = 1. if full else .48
            if not self.glow or now-self.sampled > .15 or not moving:
                gain = 0.
            self.send((ct.c_float * 64)(*self.samples), gain)
            if self.bar.ascii:
                skin.queue_draw()
        self.queue_draw()
        if not moving and (self.reduced or now - self.changed > (self.look.enter if self.look else .18)):
            self.ticking = 0
            return False
        return True

    def verse(self, cr, line, mid, wide, y, opacity):
        words, scene = line
        if not scene:
            self.write(cr, words, self.bar.colors['text'], 13, mid, wide, y, opacity)
            return
        if not words or opacity <= 0:
            return
        if self.look and words != MUSIC:
            self.dressed(cr, scene, mid, wide, y, opacity)
            return
        layout = self.layout(words, 13, None)
        long, high = layout.get_pixel_size()
        now = self.tracker.lyric_time()
        cues, start, end = scene['words'], scene['start'], scene['end']
        now = start if now is None else now
        edge, rtl = long, False
        if cues:
            at = sung(cues, now)
            if self.reduced:
                at = next((n for _, n in cues if n >= at), at)
            whole = min(int(at), len(words))
            here = layout.index_to_pos(len(words[:whole].encode()))
            rtl = here.width < 0
            edge = (here.x + here.width * (at - whole)) / Pango.SCALE
            if whole == len(words):
                edge = 0 if rtl else long
        slide = 0
        if long > wide:
            aim = edge if cues else long * max(0., min(1., ((now - start) / max(1500, min((end or start + 4000) - start, 9000)) - .1) / .75))
            slide = max(0., min(long - wide, aim - wide * (.5 if cues else aim / long)))
            if self.reduced:
                slide = min(long - wide, round(slide / wide * 2) * wide / 2)
        x, top = mid - min(long, wide)/2 - slide, round(y - high/2)
        left = mid - wide/2
        cr.save()
        cr.rectangle(left, top - 2, wide, high + 4)
        cr.clip()
        cr.push_group()

        def ink(color, strength):
            cr.set_source_rgba(*cairo_rgba(color, strength))
            cr.move_to(x, top)
            PangoCairo.show_layout(cr, layout)
        if cues:
            ink(self.bar.colors['text'], .55)
            cr.save()
            cr.rectangle(x + edge if rtl else x, top - 2, max(0, long - edge if rtl else edge), high + 4)
            cr.clip()
            cr.set_operator(cairo.OPERATOR_SOURCE)
            cr.set_source_rgba(0, 0, 0, 0)
            cr.paint()
            cr.set_operator(cairo.OPERATOR_OVER)
            ink(self.bar.accent, 1)
            cr.restore()
        else:
            ink(self.bar.colors['text'], 1)
        self.faded(cr, left, wide, long, slide, opacity)

    def strip(self, scene):
        accent, ink, scale = self.bar.accent, self.bar.colors['text'], self.get_scale_factor()
        key = scene['line'], scene['start'], accent, ink, scale, self.reduced
        if key not in self.strips:
            if len(self.strips) >= 3:
                del self.strips[next(iter(self.strips))]
            self.strips[key] = Strip(self.layout(scene['line'], 13, None), scene, scale, self.look, accent, ink, self.reduced)
        return self.strips[key]

    def dressed(self, cr, scene, mid, wide, y, opacity):
        s, clock = self.strip(scene), time.monotonic()
        now = self.tracker.lyric_time()
        now = scene['start'] if now is None else now
        long, left, slide = s.long, mid - wide/2, 0
        if long > wide:
            paced = scene['words'] or self.look.words
            aim = s.edge(now) if paced else long * max(0., min(1., ((now - scene['start']) / max(
                1500, min((scene['end'] or scene['start'] + 4000) - scene['start'], 9000)) - .1) / .75))
            slide = max(0., min(long - wide, aim - wide * (.5 if paced else aim / long)))
            if self.reduced:
                slide = min(long - wide, round(slide / wide * 2) * wide / 2)
            elif s.rtl and not paced:
                slide = long - wide - slide
        current = scene is self.current[1] or self.current[1] and scene['start'] == self.current[1]['start']
        view = View(now, clock - self.changed if current else 9., left, left + wide, self.get_height(),
                    self.bands, self.punch, self.reduced, clock)
        cr.save()
        cr.rectangle(left, 0, wide, view.high)
        cr.clip()
        cr.push_group()
        if hasattr(self.look, 'word'):
            self.look.word(cr, self, s, mid, y, 1., view)
            long = slide = 0
        else:
            self.look.paint(cr, s, mid - min(long, wide)/2 - slide, round(y - s.high/2), view)
        self.faded(cr, left, wide, long, slide, opacity)

    @staticmethod
    def faded(cr, left, wide, long, slide, opacity):
        right = left + wide
        cr.pop_group_to_source()
        if long > wide:
            fade = cairo.LinearGradient(left, 0, right, 0)
            soft = 14 / wide
            fade.add_color_stop_rgba(0, 0, 0, 0, opacity if slide < 1 else 0)
            fade.add_color_stop_rgba(soft, 0, 0, 0, opacity)
            fade.add_color_stop_rgba(1 - soft, 0, 0, 0, opacity)
            fade.add_color_stop_rgba(1, 0, 0, 0, opacity if slide > long - wide - 1 else 0)
            cr.mask(fade)
        else:
            cr.paint_with_alpha(opacity)
        cr.restore()

    def layout(self, text, size, wide):
        key = text, size, wide
        if key not in self.layouts:
            if len(self.layouts) >= 40:
                self.layouts.clear()
            layout = self.create_pango_layout(text[:512])
            layout.set_single_paragraph_mode(True)
            font = Pango.FontDescription.from_string('DejaVu Sans Mono Bold')
            font.set_absolute_size(size * Pango.SCALE)
            layout.set_font_description(font)
            if wide:
                layout.set_ellipsize(Pango.EllipsizeMode.END)
                layout.set_width(int(wide * Pango.SCALE))
                layout.set_alignment(Pango.Alignment.CENTER)
            self.layouts[key] = layout
        return self.layouts[key]

    def write(self, cr, text, color, size, mid, wide, y, opacity=1.):
        if not text or opacity <= 0:
            return
        layout = self.layout(text, size, wide)
        cr.set_source_rgba(*cairo_rgba(color, opacity))
        cr.move_to(round(mid - wide/2), round(y - layout.get_pixel_size()[1]/2))
        PangoCairo.show_layout(cr, layout)

    @staticmethod
    def padding(width):
        return 44 if width > 250 else 14

    def draw(self, _area, cr, w, h):
        if not self.options:
            return
        accent, ink = self.bar.accent, self.bar.colors['text']
        s, middle = self.state, h//2
        if self.tall:
            return
        wide = max(1, w - 2*self.padding(w) - 6)
        scene = self.current[1]
        label = s.get('artist')
        elapsed = stamp(s.get('position')) if s.get('position') is not None else ''
        if self.over and s.get('length'):
            elapsed += ' / ' + stamp(s['length'])
        detail = '  /  '.join(filter(None, [label, elapsed]))
        look = self.look if scene and self.current[0] != MUSIC else None
        if look and not look.following:
            pass
        elif scene:
            self.write(cr, scene['next'], ink, 10, w/2, wide, middle+9, .5)
        else:
            self.write(cr, detail.upper(), accent, 10, w/2, wide, middle-8)
        t = 1. if self.reduced else min(1., (time.monotonic() - self.changed)/(.12 if self.over else .18))
        t = 1 - (1-t)**3
        y = middle + (look.lift if look else -6 if scene else 6 if detail else 0)
        self.verse(cr, self.old, w/2, wide, y-7*t, 1-t)
        self.verse(cr, self.current, w/2, wide, y+7*(1-t), t)
