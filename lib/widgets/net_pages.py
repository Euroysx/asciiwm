"""The pages behind Wi-Fi: VPN and Tailscale, DNS, and the details, hotspot, airplane mode and proxy."""
import shutil

from kit import GLib, Gtk, empty, label, row
from gadgets import copy
import lang
import net_data as nd
from pages import back, choose_file, even, field, light, line, pick, set_switch, start, swap, title, toggle


class VpnPage:
    def __init__(self, pages):
        self.pages, self.seen, self.nodes, self.asked, self.chosen = pages, None, None, None, None
        head, self.items = pages.page('vpn', 'VPN', self.read, self.draw)
        self.tail = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
        self.items.append(self.tail)
        title(self.tail, 'TAILSCALE')
        self.power = toggle(self.tail, 'Tailscale', 'Your private network between your own devices', self.flip)
        self.exit, self.exit_note = pick(self.tail, 'Way to the internet', '', lambda: pages.go('exits', 'Way to the internet'),
                                         'The device or country your traffic leaves from')
        self.names = toggle(self.tail, 'Names from Tailscale', 'Tailscale answers every name. Off: your own DNS choice counts', self.flip_names)
        self.near = toggle(self.tail, 'Reach devices at home', 'Printers and other devices nearby stay reachable while traffic leaves elsewhere',
                           lambda on: self.set(f'--exit-node-allow-lan-access={str(on).lower()}'))
        self.allow = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
        self.allow.append(label('Tailscale only listens to the administrator. Allow your account once and this works from here on.', 'small', wrap=True))
        swap(self.allow, 'Allow my account', self.permit, ['primary'])
        self.tail.append(self.allow)
        title(self.items, 'YOUR VPNS')
        self.list = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.items.append(self.list)
        self.ask = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
        self.prompt = label('', 'small', wrap=True)
        self.ask.append(self.prompt)
        reply = row(6)
        self.secret = field(reply, 'Password', self.enter, secret=True)
        swap(reply, 'Connect', self.enter, ['primary'])
        swap(reply, 'Cancel', self.cancel, ['ghost'])
        self.ask.append(reply)
        head.append(self.ask)
        swap(self.items, 'Add from a file…', self.add).set_tooltip_text('A WireGuard .conf or an OpenVPN .ovpn file from your provider')

        head, self.exits = pages.page('exits', None, nd.tailscale, self.draw_exits, 'vpn')
        self.find = field(head, 'Search a country or device')
        self.find.connect('changed', lambda _: self.show_exits())

        _, box = pages.page('vpn-one', None, self.read_one, self.draw_one, 'vpn')
        self.auto = toggle(box, 'Connect by itself', 'Starts with the PC and comes back after sleep', self.flip_auto)
        self.account = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        title(self.account, 'ACCOUNT')
        self.user = field(self.account, 'User name')
        self.key = field(self.account, 'Password, saved for next time', self.keep, secret=True)
        swap(self.account, 'Save', self.keep, ['primary'])
        box.append(self.account)
        swap(box, 'Remove this VPN', self.remove)

    def read(self):
        return nd.tailscale(), nd.vpns()

    def draw(self, data, _done):
        ts, found = data
        self.tail.set_visible(bool(ts))
        if ts:
            set_switch(self.power, ts['on'])
            self.exit.set_sensitive(ts['on'])
            self.exit_note.set_text(lang.own(ts['exit']) if ts['exit'] else 'direct')
            light(self.exit, bool(ts['exit']) and ts['on'])
            set_switch(self.names, ts['names'])
            self.names.row.set_visible(ts['known'] and ts['on'])
            set_switch(self.near, ts['lan'])
            self.near.row.set_visible(ts['known'] and ts['on'] and bool(ts['exit']))
        if found != self.seen:
            self.seen = found
            empty(self.list)
            for p in found:
                whole = row(6)
                b, _ = pick(whole, lang.own(p['name']), 'connected' if p['active'] else 'WireGuard' if p['type'] == 'wireguard' else 'OpenVPN',
                            lambda p=p: self.connect(p), 'Click to disconnect' if p['active'] else 'Click to connect', p['active'])
                b.set_hexpand(True)
                swap(whole, '…', lambda p=p: self.open(p)).set_tooltip_text('Options')
                self.list.append(whole)
            if not found:
                self.list.append(label('None yet. Your VPN provider or your work gives you a file for it.', 'dim', wrap=True))
        on = [p['name'] for p in found if p['active']]
        if ts and ts['on'] and ts['exit'] and not ts['answers']:
            self.pages.note('The chosen way to the internet is offline')
        else:
            self.pages.note(lang.own(' · '.join(on)) if on else '')

    def refused(self, said):
        """Tailscale did not listen to this account: show how to change that."""
        self.allow.set_visible(said == 'allow')
        if said == 'allow':
            self.pages.go('vpn')
            self.pages.say('Not allowed yet')

    def tailed(self, *args, text='Saving…'):
        self.pages.work(lambda: nd.tail(*args), text, self.refused)

    def set(self, *args):
        self.tailed('set', *args)

    def flip(self, on):
        if on:
            def job():
                ts = nd.tailscale() or {}
                why = nd.tail('up', '--timeout=12s', timeout=15)
                if why == 'allow':
                    return why
                now = nd.tailscale() or {}
                if now.get('url') or ts.get('state') == 'NeedsLogin' and not now.get('on'):
                    if now.get('url'):
                        start('launch', 'alt+b', now['url'])
                        return 'Log in to Tailscale in the browser'
                    return 'Log in with tailscale up in a terminal'
                return why

            self.pages.work(job, 'Connecting…', self.refused)
        else:
            self.tailed('down', text='Disconnecting…')

    def flip_names(self, on):
        def job():
            ts, p = nd.tailscale() or {}, nd.main()
            if not on and ts.get('exit') and not ts.get('lan') and p and nd.dns(p)['choice'] == 'auto':
                return 'Choose a DNS server first. The one of your network cannot be reached from there.'
            return nd.tail('set', f'--accept-dns={str(on).lower()}')
        self.pages.work(job, 'Saving…', self.refused)

    def permit(self):
        self.pages.work(lambda: 'Ready. Try again now.' if nd.tail_allow() else 'Not allowed', 'Asking for the administrator…',
                        lambda said: self.allow.set_visible(said == 'Not allowed'))

    def draw_exits(self, ts, _done):
        now = (ts['exit'], [(n['name'], n['ip'], n['online']) for n in ts['nodes']]) if ts else None
        if now and now != self.nodes:
            self.nodes = now
            self.show_exits()

    def show_exits(self):
        empty(self.exits)
        if not self.nodes:
            return
        used, found = self.nodes
        query = self.find.get_text().casefold().strip()
        if not query:
            pick(self.exits, 'Direct', 'your own connection', lambda: self.leave_by('', None), lit=not used)
        for name, ip, online in sorted(found, key=lambda n: n[0] != used):
            if query in name.casefold():
                b, _ = pick(self.exits, lang.own(name), '' if online else 'offline', lambda name=name, ip=ip: self.leave_by(ip, name), lit=name == used)
                b.set_sensitive(online or name == used)
        if not found:
            self.exits.append(label('No device in your Tailscale network offers this yet', 'dim', wrap=True))

    def leave_by(self, ip, name):
        def job():
            ts, p = nd.tailscale() or {}, nd.main()
            safe = ip and ts.get('known') and not ts['names'] and not ts['lan'] and p and nd.dns(p)['choice'] == 'auto'
            why = nd.tail('set', '--exit-node=' + ip, *(['--accept-dns=true'] if safe else []))
            return why or (f'Traffic leaves from {name}' if name else 'Traffic takes the direct way')
        self.pages.work(job, 'Changing the way…', self.refused)

    def connect(self, p, password=None):
        def job():
            why = nd.vpn(p['uuid'], not p['active'], password)
            return why if why else f'{p["name"]} disconnected' if p['active'] else f'{p["name"]} connected'

        def after(said):
            if said == 'password':
                self.asked = p
                self.pages.say('Wrong name or password' if password else '')
                self.prompt.set_text(f'Password for {p["name"]}')
                self.secret.set_text('')
                self.ask.set_visible(True)
                self.secret.grab_focus()
        self.pages.work(job, f'Disconnecting {p["name"]}…' if p['active'] else f'Connecting to {p["name"]}…', after)

    def enter(self):
        password, p = self.secret.get_text(), self.asked
        if password and p:
            self.cancel()
            self.connect(p, password)

    def cancel(self):
        self.asked = None
        self.secret.set_text('')
        self.ask.set_visible(False)

    def add(self):
        def chosen(path):
            def job():
                name, why = nd.vpn_add(path)
                return why or f'{name} is ready. Click it to connect.'
            self.pages.work(job, 'Reading the file…')
        choose_file(self.pages.card, chosen)

    def open(self, p):
        self.chosen = p
        self.key.set_text('')
        self.user.set_text('')
        self.user.touched = False
        self.pages.go('vpn-one', lang.own(p['name']))

    def read_one(self):
        p = self.chosen
        now = next((q for q in nd.profiles() if q['uuid'] == p['uuid']), p)
        return p, now, nd.login(p['uuid']) if p['type'] == 'vpn' else None

    def draw_one(self, data, _done):
        p, now, account = data
        if p is not self.chosen:
            return
        self.auto.row.set_visible(p['type'] == 'wireguard')
        set_switch(self.auto, now['auto'])
        self.account.set_visible(account is not None)
        if account and not self.user.touched:
            self.user.touched = True
            self.user.set_text(account[0])

    def flip_auto(self, on):
        self.pages.work(lambda p=self.chosen: None if nd.modify(p['uuid'], connection__autoconnect='yes' if on else 'no') else
                        'Could not change this VPN', 'Saving…')

    def keep(self):
        name, password, p = self.user.get_text().strip(), self.key.get_text(), self.chosen
        self.key.set_text('')
        self.pages.work(lambda: 'Saved' if nd.vpn_account(p['uuid'], name, password) else 'Could not change this VPN', 'Saving…')

    def remove(self):
        p = self.chosen
        if self.pages.sure('remove', 'Click again to remove it. You need the file to add it back.'):
            self.pages.work(lambda: None if nd.forget(p['uuid']) else 'Could not change this VPN', 'Removing…',
                            lambda said: said or self.pages.go('vpn'))


class DnsPage:
    def __init__(self, pages, vpn):
        self.pages, self.vpn, self.now, self.rows = pages, vpn, None, {}
        head, items = pages.page('dns', 'DNS', self.read, self.draw)
        self.about = label('DNS finds the address behind every name you open', 'small', wrap=True)
        head.append(self.about)
        self.over = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
        self.over_text = label('', 'warn', wrap=True)
        self.over_text.add_css_class('small')
        self.over.append(self.over_text)
        self.over_button = swap(self.over, 'Use my choice with Tailscale too', self.take_over)
        head.append(self.over)
        self.rows['auto'] = pick(items, 'Automatic', 'from your network', lambda: self.choose('auto'))
        for key, (name, _, servers) in nd.DNS.items():
            self.rows[key] = pick(items, lang.own(name), nd.ABOUT[key], lambda key=key: self.choose(key), ' · '.join(servers[:2]))
        own = row(6)
        self.own = field(own, 'Your own, like 10.0.0.1', lambda: self.choose('own'))
        self.use = swap(own, 'Use', lambda: self.choose('own'))
        items.append(own)
        self.secure = toggle(items, 'Encrypted', 'Nobody on the way can read or change the names you look up', self.flip_secure)
        self.every = toggle(items, 'On every saved network', 'The next choice counts for all networks this PC knows', self.flip_every)
        set_switch(self.every, False)
        tools, _ = even(('Test the speed', self.test), ('Clear the memory', self.flush))
        tools.get_last_child().set_tooltip_text('Forgets remembered addresses. Helps when a site has moved')
        items.append(tools)

    def read(self):
        p = nd.main()
        return p, p and nd.dns(p), nd.resolved()

    def draw(self, data, _done):
        p, got, resolved = data
        self.now = data
        for b, _ in self.rows.values():
            b.set_sensitive(bool(p))
        self.use.set_sensitive(bool(p))
        self.secure.row.set_visible(resolved)
        if not p:
            self.pages.note('Connect to a network first')
            return
        for key, (b, _) in self.rows.items():
            light(b, key == got['choice'])
        light(self.use, got['choice'] == 'own')
        if got['choice'] == 'own' and not self.own.get_text() and not self.own.has_focus():
            self.own.set_text(', '.join(got['servers']))
        set_switch(self.secure, got['secure'])
        taker = got['taker'] or ''
        tail = taker.startswith('tailscale')
        self.over.set_visible(bool(taker))
        self.over_button.set_visible(tail and got['choice'] != 'auto')
        if taker:
            self.over_text.set_text('Tailscale answers every name while it is on. Your choice here waits until then.' if tail else
                                    f'{taker} answers every name while it is on')
        self.pages.note(lang.own(f'{p["name"]} · ' + (', '.join(got['used'][:2]) or '—')))

    def choose(self, key, secure=None):
        p, got, _ = self.now
        servers = ()
        if key == 'own':
            servers = nd.addresses(self.own.get_text())
            if not servers:
                self.pages.say('Write one to four addresses, like 10.0.0.1, 10.0.0.2')
                return
        secure = got['secure'] if secure is None else secure
        every = self.every.get_active()

        def job():
            why = nd.set_dns(p, key, servers, secure and key != 'auto', every)
            if why:
                return why
            if key == 'auto':
                ts = nd.tailscale()
                if ts and ts['on'] and ts['known'] and not ts['names']:
                    nd.tail('set', '--accept-dns=true')
                return 'Your network chooses again'
            return 'Saved'
        self.pages.work(job, 'Asking the server…')

    def flip_secure(self, on):
        choice = self.now[1]['choice']
        if choice == 'auto':
            back(self.secure)
            self.pages.say('Choose a server first. The one of your network has no encryption.')
        elif choice == 'own':
            self.own.set_text(', '.join(self.now[1]['servers']))
            self.choose('own', on)
        else:
            self.choose(choice, on)

    def flip_every(self, on):
        self.every.known = on

    def take_over(self):
        self.pages.work(lambda: nd.tail('set', '--accept-dns=false') or 'Your choice answers every name now', 'Saving…', self.vpn.refused)

    def test(self):
        known = {key: servers[0] for key, (_, _, servers) in nd.DNS.items()}
        p, got, _ = self.now
        if got and got['choice'] == 'auto' and got['used']:
            known['auto'] = got['used'][0]
        found = {}

        def job():
            times = nd.speeds(list(known.values()))
            found.update({key: times[server] for key, server in known.items()})
            best = min((t for t in found.values() if t is not None), default=None)
            if best is None:
                return 'No server answered'
            name = next(key for key, t in found.items() if t == best)
            return 'Your network is the fastest' if name == 'auto' else f'{nd.DNS[name][0]} is the fastest from here'

        def after(_said):
            for key, t in found.items():
                self.rows[key][1].set_text(lang.own(f'{t:.0f} ms') if t is not None else 'no answer')
        self.pages.work(job, 'Asking every server…', after)

    def flush(self):
        self.pages.work(lambda: 'Forgotten. Names are looked up again.' if nd.flush() else 'Nothing to clear here', '')


class MorePage:
    PROXIES = ('none', 'manual', 'auto')

    def __init__(self, pages, show_code):
        self.pages, self.show_code, self.facts, self.filled, self.mode, self.live, self.armed = pages, show_code, None, False, None, None, None
        _, items = pages.page('more', 'More', self.read, self.draw)
        title(items, 'THIS CONNECTION')
        self.about = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
        items.append(self.about)
        self.outside = swap(items, 'Show my public address', self.public)
        self.outside.set_tooltip_text('Asks cloudflare.com how this PC looks from outside')
        tools, (_, self.expert) = even(('Stability', lambda: start('awmw', 'toggle', 'network')),
                                          ('Expert settings', lambda: start('launch', 'nm-connection-editor')))
        self.expert.set_visible(bool(shutil.which('nm-connection-editor')))
        items.append(tools)
        self.plane = toggle(items, 'Airplane mode', 'Wi-Fi and Bluetooth off together, and back as they were', self.fly)

        self.spot = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        title(self.spot, 'HOTSPOT')
        self.air = toggle(self.spot, 'Share this connection', 'Phones and other devices join this PC over Wi-Fi', self.hotspot)
        self.name = field(self.spot, 'Name of the hotspot')
        self.key = field(self.spot, 'Password, 8 or more characters', secret=True)
        self.show = swap(self.spot, 'Code for phones', lambda: show_code(self.invitation, 'more'))
        self.wall = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, visible=False)
        self.wall.append(label('Your firewall keeps other devices out of the hotspot', 'warn', wrap=True))
        swap(self.wall, 'Let them in', self.open_wall, ['primary']).set_tooltip_text(
            'Adds three ufw rules named AsciiWm hotspot, only for devices on the hotspot')
        self.spot.append(self.wall)
        items.append(self.spot)

        self.proxy = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        title(self.proxy, 'PROXY')
        choices, self.choices = even(('None', lambda: self.set_proxy('none')), ('Server', lambda: self.pick_proxy('manual')),
                                        ('Setup file', lambda: self.pick_proxy('auto')))
        self.proxy.append(choices)
        self.where = row(6)
        self.address = field(self.where, '192.168.1.10:8080', lambda: self.set_proxy(self.mode))
        swap(self.where, 'Save', lambda: self.set_proxy(self.mode), ['primary'])
        self.where.set_visible(False)
        self.proxy.append(self.where)
        self.proxy.append(label('For browsers and apps that follow the desktop', 'small', wrap=True))
        items.append(self.proxy)

    def read(self):
        p = nd.main()
        device = nd.ap_device()
        return p and nd.details(p['device']), nd.hotspot(), device, nd.flying(), nd.proxy(), bool(device) and nd.walled(device)

    def draw(self, data, _done):
        facts, spot, device, flying, proxy, walled = data
        if facts != self.facts:
            self.facts = facts
            empty(self.about)
            for name, value in facts or ():
                inner, words = line(self.about, name, lang.own(value), 'Click to copy')
                words.set_ellipsize(3)
                words.set_max_width_chars(26)
                click = Gtk.GestureClick()
                click.connect('released', lambda *_, value=value: self.copy(value))
                inner.add_controller(click)
            if not facts:
                self.about.append(label('Not connected', 'dim'))
        set_switch(self.plane, flying)
        self.spot.set_visible(bool(device))
        set_switch(self.air, spot['on'])
        self.show.set_visible(spot['on'])
        self.wall.set_visible(spot['on'] and walled)
        self.live = spot, device
        for w in (self.name, self.key):
            w.set_sensitive(not spot['on'])
        self.proxy.set_visible(proxy is not None)
        if not self.filled:
            self.filled = True
            self.name.set_text(spot['name'])
            self.key.set_text(spot['password'] or nd.new_password())
            if proxy:
                self.show_proxy(proxy['mode'], proxy)
        self.pages.note('')

    def copy(self, value):
        self.pages.work(lambda: f'Copied {value}' if copy(('text/plain;charset=utf-8', value.encode())) else 'Could not copy', '')

    def public(self):
        def job():
            got = nd.public()
            return (f'{got[0]} · {got[1]}' if got[1] else got[0]) if got else 'No answer from outside'
        self.pages.work(job, 'Asking…', lambda said: self.pages.say(lang.own(said) if '.' in said or ':' in said else said, 30))

    def fly(self, on):
        if on and not self.pages.sure('fly', 'Switch it on again to go offline'):
            back(self.plane)
            return
        self.pages.work(lambda: None if nd.fly(on) else 'Could not switch everything', 'Switching…')

    def hotspot(self, on):
        spot, device = self.live
        if not on:
            self.pages.work(lambda: 'The hotspot is off' if nd.hotspot_stop() else 'Could not disconnect', 'Switching off…')
            return
        name, password = self.name.get_text().strip(), self.key.get_text()

        def job():
            p = nd.main()
            if p and p['device'] == device and self.armed != device:
                self.armed = device
                return 'This stops your own Wi-Fi: one card cannot do both. Switch it on again to go ahead.'
            self.armed = None
            return nd.hotspot_start(name, password) or f'Other devices can join {name} now'

        def after(_said):
            GLib.timeout_add_seconds(12, self.disarm)
        self.pages.work(job, 'Starting the hotspot…', after)

    def open_wall(self):
        device = self.live[1]
        self.pages.work(lambda: 'Other devices can use the hotspot now' if nd.let_in(device) else 'The firewall was not changed',
                        'Asking for the administrator…')

    def disarm(self):
        self.armed = None
        return False

    def invitation(self):
        spot = nd.hotspot()
        return (spot['name'], spot['password'], False) if spot['uuid'] else None

    def show_proxy(self, mode, proxy=None):
        self.mode = mode
        for key, b in zip(self.PROXIES, self.choices):
            light(b, key == mode)
        self.where.set_visible(mode != 'none')
        self.address.set_placeholder_text('https://example.com/proxy.pac' if mode == 'auto' else '192.168.1.10:8080')
        if proxy:
            self.address.set_text(proxy['url'] if mode == 'auto' else f'{proxy["host"]}:{proxy["port"]}' if proxy['host'] else '')

    def pick_proxy(self, mode):
        self.show_proxy(mode)
        self.address.set_text('')
        self.address.grab_focus()
        self.pages.say('Type the address, then Save')

    def set_proxy(self, mode):
        text = self.address.get_text()

        def after(said):
            if said in ('Saved', 'No proxy'):
                self.show_proxy(mode)
        self.pages.work(lambda: nd.set_proxy(mode, text) or ('Saved' if mode != 'none' else 'No proxy'), 'Saving…', after)
