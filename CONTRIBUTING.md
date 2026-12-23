# Contributing

Thanks for looking. Small pull requests about one thing are the easiest to merge. For something big, open an issue first so nobody works for nothing.

## Try a change safely

Install into a throwaway folder; your real setup is not touched:

```sh
./setup.sh --prefix /tmp/castle-try
/tmp/castle-try/start
```

Run the tests:

```sh
/usr/bin/python3 -m unittest discover -s tests
/usr/bin/python3 tests/headless/fly.py /tmp/castle-try/infinitycastlewm            # tour, signs, recorder
/usr/bin/python3 tests/headless/soak.py /tmp/castle-try/infinitycastlewm           # leaks and crashes over many rounds
/usr/bin/python3 tests/headless/check.py --jump /tmp/castle-try/infinitycastlewm   # bar, settings, cards
```

The headless ones start a private desktop with its own home and a virtual mouse. They never click on yours.

## Where things are

| | |
| --- | --- |
| `bin/castle`, `lib/castlelib.py` | the command and what everything shares |
| `lib/tour.py`, `lib/record.py` | the camera path and the recorder |
| `lib/widgets/` | one file per card; `kit.py` draws the frame |
| `lib/eye/` | the scenes, in C |
| `web/` | the same scenes as a [web page](https://euroysx.github.io/infinitycastlewm/): `web/build.sh OUTDIR` |
| `tools/media.sh` | films every picture in the README on a private desktop |
| `widgets/bar.py` | the status bar |
| `compositor/` | the compositor, in Rust |
| `build/` | two small fixes to the libraries it uses |

## A new scene

A scene is one function that fills a grid of coloured characters each frame and knows where the pointer is. Copy a short one from `lib/eye/scenes.h`, add its name beside the others, then add it to `BACKDROPS` in `lib/castlelib.py` and `TRACKING` in `bin/castle`. Three rules: draw it yourself, make it react to the pointer, and let it come to rest when the pointer does, so it costs nothing while you work.

## A new card

Copy `lib/widgets/stopwatch.py`. Register its name and size in `lib/castlelib.py` and its title in `lib/widget_tools.py`. A card only polls while it is open, says so when a reading is not available, and asks twice before it ends or deletes something.

## Compositor changes

The source is in `compositor/`; `./setup.sh --rebuild` builds what is there. It is a fork of [driftwm](https://github.com/malbiruk/driftwm), so a fix that would help its users too is worth sending there as well.
