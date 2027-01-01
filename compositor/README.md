# The AsciiWm compositor

A Wayland compositor with an infinite canvas, made to run as a window of another desktop. Build and install it with `./setup.sh` in the folder above; that also sets up the bar, tools and scenes.

It is a modified version of an earlier compositor, under the same GPL-3.0-or-later [license](LICENSE); the origin and copyright are in [NOTICE](../NOTICE). What changed, besides the name:

- frames follow the host desktop's pace, and a hidden canvas keeps answering commands
- held keys are released when the window loses focus
- long camera flights start softly and zoom by ratio

The pages in [docs/](docs) describe every setting and command. They come from the original project and also cover running it as a full desktop session, which is not tested here.
