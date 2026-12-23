# Changelog

## 1.0.0

First tagged release.

**New**
- `drift tour` (Alt + T): the camera flies through your saved places, signs or windows, then gives you back your view and keyboard focus.
- `drift sign` (Alt + N): big names on the canvas floor, readable from far out. Click one to fly there.
- `drift record` (Alt + Shift + R): films the canvas to MP4 or GIF.
- Mission Control sizes its previews to fill the screen instead of a strip along the top.

**Faster and steadier**
- DriftWM 0.24.0. Apps inside the canvas can use the graphics card, and recording a hidden canvas no longer hangs.
- Long flights start softly and zoom by ratio. The first frame from 10% to 100% magnifies 1.06 times; it was 4.7.

**Fixed**
- Installing on a current Arch system. libdisplay-info 0.4 made the old pin impossible to build.
- `./setup.sh` rebuilds a compositor that no longer starts after a system update.
- A fresh install opened on a missing background.
