#!/usr/bin/python3
import os, subprocess, gi, sys, signal
from pathlib import Path
sys.path[:0]=[str(Path(__file__).resolve().parent),str(Path(__file__).resolve().parent/'widgets')]
launcher=str(Path(__file__).resolve().parent/'launch')
if len(sys.argv)==1:
    try:
        import news
        if news.instead(): sys.exit()
    except (ImportError,OSError): pass
signal.signal(signal.SIGCHLD,signal.SIG_IGN)
os.environ.pop('AWM_NO_CASCADE',None)
CHILD=dict(os.environ)
os.environ.setdefault('GSK_RENDERER','cairo')
def start(token): subprocess.Popen([launcher,token],env=CHILD)
gi.require_version('Gtk','4.0')
from gi.repository import Gtk, Gdk, GLib
GLib.set_prgname('awm-guide')
Gtk.init()
css = Gtk.CssProvider()
CSS = """
window { background:#141b2a; color:#edf2ff; font-family:'Google Sans Flex',sans-serif; font-size:16px; border-radius:18px; }
.main { padding:26px 30px 25px; border:1px solid #35435a; border-radius:18px; }
.title { font-weight:700; font-size:26px; letter-spacing:-1px; }
.brand { color:#86e0d1; letter-spacing:3px; font-size:12px; font-weight:750; }
.hint { color:#adbad3; font-size:15px; }
.key { color:#e0e6ff; font-weight:600; }
button { background:#263449; color:#e8edff; border:0; border-radius:12px; min-height:38px; padding:5px 18px; box-shadow:none; font-weight:600; }
button:hover { background:#374961; }
button.primary { background:#95e5d7; color:#0c3136; }
button.primary:hover { background:#b4f4e8; }
button.close { padding:0; min-width:30px; min-height:30px; border-radius:20px; font-size:19px; }
separator { background:#2c384d; margin:6px 0; }
"""
Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_USER+1)
loop=GLib.MainLoop()
lib=tint=None
shortcut=''
keys=str
session=False
try:
    import awmlib, chars, lang, tint
    lang.follow()
    tint.wear()
    shortcut=awmlib.canvas_fullscreen_key()
    keys=awmlib.keys; session=awmlib.is_session()
    lib=chars.painter() if awmlib.cards_ascii() else None
except ImportError:
    pass
w=Gtk.Window(title='AsciiWm · Quick start',decorated=False,resizable=False)
w.connect('close-request',lambda *_: loop.quit())
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=11,css_classes=['main'])
word=(chars.heading('GUIDE',lib),'GUIDE') if lib else None
if lib: CSS+='.hint, .key, button { font-size:12px; } .title { font-size:19px; } button { padding:3px 10px; }'
(tint.css if tint else Gtk.CssProvider.load_from_string)(css,CSS)
w.set_child(chars.dressed(box,word=word,lib=lib) if lib else box)
def row():
    r=Gtk.Box(spacing=14); box.append(r); return r
def label(r,text,style,expand=False):
    r.append(Gtk.Label(label=keys(text),xalign=0,hexpand=expand,css_classes=[style]))
def button(r,text,style,fn):
    b=Gtk.Button(label=keys(text),hexpand=style!='close',css_classes=[style]); b.connect('clicked',lambda *_: fn()); r.append(b)
def table(pairs):
    """Two side by side, so the guide fits on a small screen."""
    g=Gtk.Grid(column_spacing=16,row_spacing=7); box.append(g)
    half=-(-len(pairs)//2)
    for i,(text,shortcut) in enumerate(pairs):
        at=i//half*2
        g.attach(Gtk.Label(label=text,xalign=0,hexpand=True,css_classes=['hint'],margin_start=14 if at else 0),at,i%half,1,1)
        g.attach(Gtk.Label(label=keys(shortcut),xalign=1,css_classes=['key']),at+1,i%half,1,1)
r=row()
if lib: r.append(word[0]); label(r,'','brand',True)
else: label(r,'AWM   /   CANVAS','brand',True)
button(r,'[x]' if lib else '×','close',w.close)
if len(sys.argv)>1:
    label(box,sys.argv[1]+' is already running','title')
    label(box,'This running Wine window cannot move between displays.','hint')
    label(box,'Switch back to the original window. No second copy was started.','hint')
    w.present(); loop.run(); sys.exit()
label(box,'Infinite workspace','title')
label(box,'Drag empty space to pan. Scroll over it to zoom.','hint')
if shortcut:
    label(box,shortcut+' · Toggle fullscreen for the whole canvas','key')
r=row(); r.set_margin_top(10); r.set_margin_bottom(5)
button(r,'Apps    Alt + D','primary',lambda:start('alt+d'))
button(r,'Terminal    Alt + Enter','secondary',lambda:start('alt+return'))
button(r,'Files    Alt + E','secondary',lambda:start('alt+e'))
r=row()
button(r,'Firefox    Alt + B','secondary',lambda:start('alt+b'))
button(r,'Keyboard    Alt + /','secondary',lambda:start('alt+slash'))
button(r,'Guide    Alt + H','secondary',lambda:start('--welcome'))
label(box,'Super + L locks the screen. Super + Shift + E logs out.' if session else 'AsciiWm uses separate browser and messaging profiles.','hint')
box.append(Gtk.Separator())
table([('Move / resize a window','Alt + left / right drag'),('Show all windows','Alt + W'),('Reset zoom','Alt + 0'),('Overview 25% / map 10%','Alt + 9 / Alt + 8'),('Fit / pin / suspend','Alt + X / P / S'),('Text editor','Alt + M'),('Bookmarks 1-4','Alt + 1…4'),('Tour / record / name a place','Alt + T / Shift + R / N'),('Snip / full capture','Alt + Shift + S / P'),('Full keyboard sheet','Alt + /'),('Recent captures','Alt + Shift + G')])
box.append(Gtk.Separator())
table([('Save / load a layout','awm layout save W  ·  awm layout load W'),('Arrange windows','Alt + Shift + A'),('Window Jump / previews','Alt + J  ·  Tab'),('Change the backdrop','Alt + Shift + B  ·  awm bg list'),('Widget picker / dock + clock','Alt + Shift + I  /  Alt + I')])
w.present(); loop.run()
