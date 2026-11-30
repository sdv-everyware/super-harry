# super-harry

**The same harry as AOSP, only faster, touchier and friendlier with Wayland.**

harry is Google's Rust UI runtime in AOSP: you design a screen in Figma, write its logic in Rust,
and harry draws it on the GPU. AOSP builds it for the displays of a car. super-harry takes it
to other embedded devices, with what they need: several processes on one screen, smooth frames on
small chips, and real touch.

[Upstream on AOSP](https://android.googlesource.com/platform/packages/services/display_safety) · branch `everyware-17.0.0_r1`

<img alt="harry from AOSP, and what super-harry adds: Wayland zones, faster frames, touch fixes" src="docs/building-blocks.svg" width="880">

## How harry works

<img alt="One frame: a touch or new data goes through the reducer, the presenter, the design tree and the layout on the reducer thread; Impeller draws it on the render thread" src="docs/one-frame.svg" width="880">

## What super-harry adds

### New: other apps inside your screen

One harry app is the main app and owns the screen. Other apps, each in its own process, are shown
inside it, each in its own zone:

- **The main app decides where the zones are.** A zone is a frame of its Figma design that the
  app gives a tag: the frame `#main/zone-a` gets the tag `#zone/a` (the smart home panel does it in
  [`ui_model.rs`](https://github.com/sdv-everyware/smarthome-app/blob/main/src/ui_model.rs#L22-L60)).
- **Each app says which zone it is shown in.** A harry app names its tag when it starts
  ([`zone_tag`](reference/platforms/har-platform-android/src/looper/android.rs#L646-L664) in its display parameters, sent with
  [`har_zone`](framework/protocols/har-zone/har-zone.xml)). An ordinary Wayland app, such as a
  browser (experimental), names none and gets the main app's default tag
  ([`xdg_default_tag`](framework/graphics/har-gl-context/src/wayland_bridge/bridge.rs#L53-L73)).
- Touch on a zone goes to the app shown there.

<img alt="The main harry app has a frame per zone, each with a tag; harry app A names #zone/a, harry app B names #zone/b, and a browser without a tag gets the default #zone/browser" src="docs/zones.svg" width="880">

On the smart home panel the browser zone is the frame `#panel/browser`, with the tag
`#zone/browser` as the default.

<img alt="Wayland apps send buffers to the harry panel, which is the compositor; the bridge shows each buffer in its zone, in the GL frame or on a display plane" src="docs/wayland-zones.svg" width="880">

How a frame of an app reaches the screen:

1. The app connects to the panel, which is the Wayland compositor
   ([`har-wayland-server`](framework/graphics/har-wayland-server/har_wayland_server.c)). A harry app binds its surface to its tag with
   [`har_zone`](framework/protocols/har-zone/har-zone.xml) (`bind(surface, tag)`, from
   [`zone_tag`](reference/platforms/har-platform-android/src/looper/android.rs#L646-L664)); a browser (Cog, experimental) uses plain xdg-shell and lands in
   the default zone.
2. The app renders on the GPU and sends the buffer: a [dmabuf](framework/graphics/har-wayland-server/har_wayland_server.c#L421) with explicit sync,
   or wl_shm. [`wl_drm`](framework/protocols/wl-drm/wayland-drm.xml) tells a Mesa EGL client which
   GPU to use, so it does not fall back to software. A harry app does this in
   [`wayland_surface`](framework/graphics/har-gl-context/src/wayland_surface), a
   [context kind](framework/graphics/har-gl-context/README.md#context-kinds) of har-gl-context
   (`HarGlContextId::WaylandSurface`) that the client variant of the platform
   (`libharry_app_platform_specific_client`) creates.
3. [`wayland_bridge`](framework/graphics/har-gl-context/src/wayland_bridge/bridge.rs) turns the buffer into an external image of that zone, and harry
   draws it with the rest of the screen. Opt-in ([`BridgeConfig::zone_plane`](framework/graphics/har-gl-context/src/wayland_bridge/bridge.rs#L53-L73)), a
   dmabuf zone gets a display plane of its own under the screen instead, and only that plane is
   committed ([`zone_plane.rs`](framework/graphics/har-gl-context/src/direct_rendering/zone_plane.rs)).
   The zone planes join the display's flips as its
   [scanout listener](framework/graphics/har-gl-context/README.md#building-blocks), which the app
   registers with
   [`listen_for_zone_planes`](framework/graphics/har-gl-context/src/wayland_bridge/mod.rs#L43-L48)
   before it creates the looper.
4. The panel sends the frame callback when the frame is shown (at most
   [`zone_max_fps`](framework/graphics/har-gl-context/src/wayland_bridge/bridge.rs#L53-L73)), and a touch that starts on the zone goes to the app as
   [`wl_touch`](framework/graphics/har-wayland-server/har_wayland_server.c#L1451-L1537), in zone coordinates.

### Faster

| Before | Now |
|---|---|
| reducer and drawing one after the other: 24 fps on the dashboard | two frames in flight: the next frame is built while this one is drawn |
| the whole scene rebuilt every frame: 15 ms of CPU | pictures kept between frames |
| a new text, such as the clock, laid out the whole screen: ~65 ms | only that text and its parents are laid out again |
| a document swap waited until the old document was freed: 1031 to 1039 ms to the first new frame (28 000 views, on an RB3) | the old one is freed on a thread of its own: 618 to 737 ms |

Measured on a 1920 x 1080 smart home panel unless the row says otherwise; each number is from
the commit that made the change.

### Fixed

- Touch is scaled to the display, and a touch device plugged in later is opened.
- A tap hits a node where it is drawn, also while it slides or scrolls.
- A slider's fill and thumb stay in place.
- A buffer smaller or larger than its zone is scaled to fill the zone.

## Inside harry

| Block | What it does |
|---|---|
| [`harry`](framework/harry) | the app framework: reducer, UI model, frames |
| [`squoosh`](framework/squoosh), [`har-layout`](framework/har-layout) | the design as a tree, and its layout |
| [`customizations`](framework/customizations), [`harry-animation`](framework/harry-animation) | the app's values on the design's nodes, and their animations |
| [`display_list`](framework/display_list), [`impeller-renderer`](framework/graphics/impeller-renderer) | drawing commands, drawn with Impeller |
| [`har-gl-context`](framework/graphics/har-gl-context) | the GL contexts: a display over KMS, a pbuffer, a zone of another app |
| [`platforms`](reference/platforms), [`har-user-input-evdev`](reference/har-user-input-evdev) | Android, Linux and headless loopers, touch |
| [`har-zone`](framework/protocols/har-zone), [`har-wayland-server`](framework/graphics/har-wayland-server), [`har-wayland-client`](framework/graphics/har-wayland-client) | Wayland zones (new in super-harry) |

## Quick start

From the root of an AOSP tree:

```bash
m libharry harry_test
(cd out/host/linux-x86/nativetest64/harry_test && ./harry_test)
```

Apps to read or start from: [`smarthome-app`](https://github.com/sdv-everyware/smarthome-app),
the smart home panel, and [`tv-app`](https://github.com/sdv-everyware/tv-app), the reference app
of the [EveryWare UI library](https://github.com/sdv-everyware/ui-lib).

## Branches

`aosp-17.0.0_r1` is the AOSP import, `everyware-17.0.0_r1` is that import plus our commits. A
new AOSP release gets the same pair, with our commits rebased onto it. Apache-2.0, as in AOSP.
