# super-harry

harry is the Rust UI runtime of AOSP's `packages/services/display_safety`: it draws a
DesignCompose document (`.dcf`) with Impeller and runs the apps written against it. This
repository is harry as SDV EveryWare builds it: the AOSP code at the tag `android-17.0.0_r1`,
and on top of it the commits EveryWare needs for a smart home panel on a Qualcomm RB3
(1920 x 1080 over HDMI, touch).

Branches:

| Branch | What it holds |
|---|---|
| `everyware-17.0.0_r1` | the AOSP import and our commits; the EveryWare manifest checks this out at `packages/services/display_safety` |
| `aosp-17.0.0_r1` | the import alone: the AOSP tree at the tag `android-17.0.0_r1`, without three files over GitHub's limit of 100 MB that no build file uses (the import commit names them) |

A new AOSP release gets the same pair of branches (`aosp-<release>`, `everyware-<release>`), our
commits rebased onto the new import.

What our commits change, in order:

- impeller: `Default` for `Context` is derived (clippy, which the Rust build runs with `-D warnings`).
- harry: a text node's customizations are shared, not cloned per node; a list item's
  customizations reach layout and animation; a node is hit-tested where it is drawn.
- harry: pass timing in the frame log, and the next frame's resolved tree is copied off the
  render thread.
- har-user-input-evdev: touch is scaled to the display; a device that appears after the start
  is opened.
- harry: a text change lays its node out again in place; one tree per display, no copy per
  frame; pictures are kept between frames; list entries share the drawn style and list buffers
  are pooled; one frame per frame drawn; two frames in flight (the reducer builds the next
  frame while the looper draws).

Build and test as in AOSP, from the tree root:

```bash
# WHAT: harry and its host tests
# WHY: the check after a change here; harry_test needs the data directory as its cwd
m harry harry_test
(cd out/host/linux-x86/nativetest64/harry_test && ./harry_test)
```

The code is Apache-2.0, as in AOSP (LICENSE). The apps of EveryWare that run on harry live in
their own repositories (`tv-app`, `hub-app`, `pairs-app`, `smarthome-app`) and are checked out
under `utils/` by the manifest.
